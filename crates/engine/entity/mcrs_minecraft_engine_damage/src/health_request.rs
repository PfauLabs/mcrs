use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::{Message, MessageCursor, Messages};
use bevy_ecs::resource::Resource;
use bevy_ecs::system::{Commands, Local, Query, Res, ResMut};
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_damage::{
    HURT_COOLDOWN, HealthState, HitRecordState, HurtTimersState, max_health,
};
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_mob_attributes::{AttributeChanged, Attributes};
use mcrs_minecraft_entity_key::RequestRun;
use mcrs_minecraft_environment_damage::{Air, FireTicks};

use crate::health::{Dying, Health, HealthParts, HealthSnapshot, HurtTimers, follow_health};
use crate::health::{TimerList, TimerWork, stated_amount};

#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct HealthRequest {
    pub target: Entity,
    pub write: HealthWrite,
}

impl HealthRequest {
    #[must_use]
    pub const fn set(target: Entity, health: f32) -> Self {
        Self {
            target,
            write: HealthWrite::Set { health },
        }
    }

    #[must_use]
    pub const fn received(target: Entity, health: f32) -> Self {
        Self {
            target,
            write: HealthWrite::Received { health },
        }
    }

    #[must_use]
    pub const fn set_damage_cooldown(target: Entity, ticks: u8) -> Self {
        Self {
            target,
            write: HealthWrite::SetDamageCooldown { ticks },
        }
    }

    #[must_use]
    pub const fn damage_event(target: Entity) -> Self {
        Self::set_damage_cooldown(target, HURT_COOLDOWN)
    }

    #[must_use]
    pub const fn set_absorption(target: Entity, absorption: f32) -> Self {
        Self {
            target,
            write: HealthWrite::SetAbsorption { absorption },
        }
    }

    #[must_use]
    pub const fn set_air(target: Entity, ticks: i16) -> Self {
        Self {
            target,
            write: HealthWrite::SetAir { ticks },
        }
    }

    #[must_use]
    pub const fn reset(target: Entity, max_health: f32) -> Self {
        Self {
            target,
            write: HealthWrite::Reset { max_health },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum HealthWrite {
    Reset { max_health: f32 },
    Set { health: f32 },
    Received { health: f32 },
    SetDamageCooldown { ticks: u8 },
    SetAbsorption { absorption: f32 },
    SetAir { ticks: i16 },
}

type Targets<'w, 's> = Query<
    'w,
    's,
    (
        HealthParts,
        Option<&'static mut Air>,
        Option<&'static mut FireTicks>,
    ),
>;

pub(crate) fn apply_health_requests(
    mut messages: ResMut<Messages<HealthRequest>>,
    mut run: Local<RequestRun<HealthRequest>>,
    mut targets: Targets,
    mut work: ResMut<TimerWork>,
    mut commands: Commands,
) {
    for (target, group) in run.groups(messages.drain(), |request| request.target) {
        let Ok((mut parts, mut air, mut fire)) = targets.get_mut(target) else {
            continue;
        };
        let mut next = parts.load();
        let mut reset = false;
        for request in group {
            match request.write {
                HealthWrite::Reset { max_health } => {
                    let Some(max_health) = stated_amount(max_health) else {
                        continue;
                    };
                    reset = true;
                    if let Some(air) = &mut air {
                        air.set_if_neq(Air::default());
                    }
                    if let Some(fire) = &mut fire {
                        fire.set_if_neq(FireTicks::default());
                    }
                    next = HealthSnapshot {
                        health: HealthState::new(max_health),
                        timers: HurtTimersState::default(),
                        record: HitRecordState::default(),
                    };
                }
                HealthWrite::Set { health } => {
                    next.health.health = stated_amount(health).unwrap_or(next.health.health);
                }
                HealthWrite::Received { health } => {
                    let Some(health) = stated_amount(health) else {
                        continue;
                    };
                    next.timers
                        .follow_received_health(next.health.health, health);
                    next.health.health = health;
                }
                HealthWrite::SetDamageCooldown { ticks } => next.timers.damage_cooldown = ticks,
                HealthWrite::SetAbsorption { absorption } => {
                    next.health.absorption =
                        stated_amount(absorption).unwrap_or(next.health.absorption);
                }
                HealthWrite::SetAir { ticks } => {
                    if let Some(air) = &mut air {
                        air.set_if_neq(Air::new(ticks));
                    }
                }
            }
        }
        parts.store(&next);
        follow_health(
            commands.reborrow(),
            &mut work,
            target,
            TimerList::of(parts.player),
            &next.health,
            &next.timers,
            parts.dying.filter(|_| !reset || next.health.has_health()),
        );
    }
}

#[derive(Resource, Default)]
pub(crate) struct ClampCursor(MessageCursor<AttributeChanged>);

type ClampTargets<'w, 's> = Query<
    'w,
    's,
    (
        &'static mut Health,
        &'static HurtTimers,
        &'static Attributes,
        Option<&'static Dying>,
        Option<&'static Player>,
    ),
>;

pub(crate) fn clamp_health(
    changed: Res<Messages<AttributeChanged>>,
    mut cursor: ResMut<ClampCursor>,
    mut targets: ClampTargets,
    mut work: ResMut<TimerWork>,
    mut commands: Commands,
) {
    for change in cursor.0.read(&changed) {
        if change.attribute != Attribute::MaxHealth {
            continue;
        }
        let Ok((mut health, timers, attributes, dying, player)) = targets.get_mut(change.target)
        else {
            continue;
        };
        let state = *health.state();
        let max = max_health(attributes.instances());
        if state.health > max {
            let next = HealthState {
                health: max,
                ..state
            };
            health.set_if_neq(Health::new(next));
            follow_health(
                commands.reborrow(),
                &mut work,
                change.target,
                TimerList::of(player),
                &next,
                timers.state(),
                dying,
            );
        }
    }
}
