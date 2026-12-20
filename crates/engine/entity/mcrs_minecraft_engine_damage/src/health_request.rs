use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::{Message, Messages};
use bevy_ecs::query::Has;
use bevy_ecs::system::{Commands, Local, Query, Res, ResMut};
use mcrs_minecraft_damage::{HealthState, HitRecordState, HurtTimersState};
use mcrs_minecraft_engine_entity::Player;

use crate::health::TimerWork;
use crate::health::{Dying, Health, HitRecord, HurtTimers, follow_health};

const LOSS_COOLDOWN: u8 = 20;
const GAIN_COOLDOWN: u8 = 10;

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
    pub const fn set_absorption(target: Entity, absorption: f32) -> Self {
        Self {
            target,
            write: HealthWrite::SetAbsorption { absorption },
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
}

type Targets<'w, 's> = Query<
    'w,
    's,
    (
        &'static mut Health,
        &'static mut HurtTimers,
        &'static mut HitRecord,
        Option<&'static Dying>,
        Has<Player>,
    ),
>;

pub(crate) fn has_health_requests(messages: Option<Res<Messages<HealthRequest>>>) -> bool {
    messages.is_some_and(|messages| !messages.is_empty())
}

pub(crate) fn apply_health_requests(
    mut messages: ResMut<Messages<HealthRequest>>,
    mut run: Local<Vec<HealthRequest>>,
    mut targets: Targets,
    mut work: Option<ResMut<TimerWork>>,
    mut commands: Commands,
) {
    run.clear();
    run.extend(messages.drain());
    run.sort_by_key(|request| request.target);
    for group in run.chunk_by(|left, right| left.target == right.target) {
        let Some(target) = group.first().map(|request| request.target) else {
            continue;
        };
        let Ok((mut health, mut timers, mut record, dying, player)) = targets.get_mut(target)
        else {
            continue;
        };
        let mut next_health = *health.state();
        let mut next_timers = *timers.state();
        let mut next_record = *record.state();
        let mut reset = false;
        for request in group {
            match request.write {
                HealthWrite::Reset { max_health } => {
                    reset = true;
                    next_health = HealthState::new(max_health);
                    next_timers = HurtTimersState::default();
                    next_record = HitRecordState::default();
                }
                HealthWrite::Set { health } => next_health.health = health,
                HealthWrite::Received { health } => {
                    if health < next_health.health {
                        next_timers.damage_cooldown = LOSS_COOLDOWN;
                    } else if health > next_health.health {
                        next_timers.damage_cooldown = GAIN_COOLDOWN;
                    }
                    next_health.health = health;
                }
                HealthWrite::SetDamageCooldown { ticks } => next_timers.damage_cooldown = ticks,
                HealthWrite::SetAbsorption { absorption } => next_health.absorption = absorption,
            }
        }
        health.set_if_neq(Health::new(next_health));
        timers.set_if_neq(HurtTimers::new(next_timers));
        record.set_if_neq(HitRecord::new(next_record));
        follow_health(
            commands.reborrow(),
            work.as_deref_mut(),
            target,
            player,
            &next_health,
            &next_timers,
            dying.filter(|_| !reset || next_health.has_health()),
        );
    }
}
