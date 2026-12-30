use bevy_ecs::entity::Entity;
use bevy_ecs::message::MessageReader;
use bevy_ecs::observer::On;
use bevy_ecs::query::With;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use bevy_ecs::system::ResMut;
use mcrs_minecraft_core::Look;
use mcrs_minecraft_damage::HitOutcome;
use mcrs_minecraft_engine_damage::Damaged;
use mcrs_minecraft_engine_entity::EntityTeleported;
use mcrs_minecraft_engine_entity_motion::Contacts;
use mcrs_minecraft_engine_health::Dying;
use mcrs_minecraft_engine_mob::MobSpawned;
use mcrs_minecraft_engine_mob::MobSwing;
use mcrs_minecraft_engine_mob::MobSwung;
use mcrs_minecraft_engine_tick::BirthClock;
use mcrs_minecraft_entity_key::TileKey;
use mcrs_minecraft_entity_kind::{ClientMotion, UpdateInterval};
use mcrs_minecraft_mob_effect::ActiveEffects;
use mcrs_minecraft_motion_state::OnGround;
use mcrs_minecraft_motion_state::{Transform, Velocity};
use mcrs_minecraft_replication::MobSignal;
use mcrs_minecraft_replication::ReportedEntry;
use mcrs_minecraft_swing::SwingModifiers;

use crate::subject::Subject;
use mcrs_minecraft_engine_entity_motion_state::MotionId;

#[derive(Resource, Debug, Default)]
pub(crate) struct MobNews {
    pub(crate) spawned: Vec<NewMob>,
    pub(crate) teleported: Vec<Entity>,
    pub(crate) strikes: Vec<Strike>,
    pub(crate) swings: Vec<Swing>,
}

#[derive(Debug)]
pub(crate) struct NewMob {
    pub(crate) entity: Entity,
    pub(crate) entries: Vec<ReportedEntry>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Strike {
    pub(crate) subject: Subject,
    pub(crate) order: usize,
    pub(crate) tile: TileKey,
    pub(crate) signal: MobSignal,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Swing {
    pub(crate) subject: Subject,
    pub(crate) signal: MobSignal,
}

impl MobNews {
    pub(crate) fn strikes_of(&self, subject: Subject) -> &[Strike] {
        let start = self
            .strikes
            .partition_point(|strike| strike.subject < subject);
        let end = self
            .strikes
            .partition_point(|strike| strike.subject <= subject);
        self.strikes.get(start..end).unwrap_or_default()
    }
}

pub(crate) fn note_teleport(teleported: On<EntityTeleported>, mut news: ResMut<MobNews>) {
    news.teleported.push(teleported.entity);
}

pub(crate) fn teleports_waiting(news: Res<MobNews>) -> bool {
    !news.teleported.is_empty()
}

pub(crate) fn take_mob_news(
    mut spawned: MessageReader<MobSpawned>,
    mut swung: MessageReader<MobSwung>,
    mut damaged: MessageReader<Damaged>,
    jumpers: Query<
        (
            &MotionId,
            &Transform,
            &Velocity,
            &OnGround,
            &ClientMotion,
            &UpdateInterval,
        ),
        With<Contacts>,
    >,
    targets: Query<(&MotionId, &Transform), With<Contacts>>,
    mut swingers: Query<
        (
            &MotionId,
            &mut MobSwing,
            Option<&ActiveEffects>,
            Option<&Dying>,
        ),
        With<Contacts>,
    >,
    clock: Res<BirthClock>,
    mut news: ResMut<MobNews>,
) {
    let news = &mut *news;
    news.spawned.extend(spawned.read().map(|spawned| NewMob {
        entity: spawned.entity,
        entries: Vec::new(),
    }));
    for struck in damaged.read() {
        let Ok((id, state)) = targets.get(struck.target) else {
            continue;
        };
        let tile = TileKey::at(state.translation);
        let subject = Subject {
            id: id.0,
            entity: struck.target,
        };
        let mut signal = |signal: MobSignal| {
            let order = news.strikes.len();
            news.strikes.push(Strike {
                subject,
                order,
                tile,
                signal,
            });
        };
        if struck.report.outcome == HitOutcome::Full {
            signal(MobSignal::Hurt {
                damage_type: struck.source.damage_type,
            });
        }
        if struck.report.died {
            signal(MobSignal::Died);
        }
    }
    for entity in news.teleported.drain(..) {
        let Ok((id, transform, velocity, on_ground, motion, interval)) = jumpers.get(entity) else {
            continue;
        };
        if !matches!(motion, ClientMotion::Simulated(_)) && *interval != UpdateInterval::Never {
            continue;
        }
        news.strikes.push(Strike {
            subject: Subject { id: id.0, entity },
            order: news.strikes.len(),
            tile: TileKey::at(transform.translation),
            signal: MobSignal::Teleported {
                position: transform.translation,
                velocity: velocity.0,
                look: Look {
                    yaw: transform.rotation.yaw(),
                    pitch: transform.rotation.pitch(),
                },
                on_ground: on_ground.0,
            },
        });
    }
    news.strikes
        .sort_unstable_by_key(|strike| (strike.subject, strike.order));
    for swung in swung.read() {
        let Ok((id, mut swing, effects, dying)) = swingers.get_mut(swung.entity) else {
            continue;
        };
        if dying.is_some_and(|dying| dying.state().corpse_removed()) {
            continue;
        }
        let duration = swung.duration.max(0);
        let modifiers = effects
            .map(|effects| SwingModifiers::from_effects(effects.amplifiers()))
            .unwrap_or_default();
        if swing.0.try_start(clock.0, duration, modifiers).is_none() {
            continue;
        }
        news.swings.push(Swing {
            subject: Subject {
                id: id.0,
                entity: swung.entity,
            },
            signal: MobSignal::Swing {
                hand: swung.hand,
                animation: swung.animation,
                duration,
            },
        });
    }
}
