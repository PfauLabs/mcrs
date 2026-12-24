use bevy_ecs::entity::Entity;
use bevy_ecs::message::MessageReader;
use bevy_ecs::query::With;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use bevy_ecs::system::ResMut;
use mcrs_minecraft_damage::HitOutcome;
use mcrs_minecraft_engine_damage::Damaged;
use mcrs_minecraft_engine_damage::Dying;
use mcrs_minecraft_engine_entity_motion::Body;
use mcrs_minecraft_engine_mob::MobSpawned;
use mcrs_minecraft_engine_mob::MobSwing;
use mcrs_minecraft_engine_mob::MobSwung;
use mcrs_minecraft_engine_tick::BirthClock;
use mcrs_minecraft_entity_key::TileKey;
use mcrs_minecraft_mob_effect::ActiveEffects;
use mcrs_minecraft_replication::{MobSignal, ReportedEntry};
use mcrs_minecraft_swing::SwingModifiers;

use crate::subject::Subject;
use mcrs_minecraft_engine_entity_motion_state::MotionId;

#[derive(Resource, Debug, Default)]
pub(crate) struct MobNews {
    pub(crate) spawned: Vec<Newborn>,
    pub(crate) strikes: Vec<Strike>,
    pub(crate) swings: Vec<Swing>,
}

#[derive(Clone, Debug)]
pub(crate) struct Newborn {
    pub(crate) entity: Entity,
    pub(crate) entries: Vec<ReportedEntry>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Strike {
    pub(crate) subject: Subject,
    pub(crate) order: usize,
    pub(crate) tile: TileKey,
    pub(crate) signal: Option<MobSignal>,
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

pub(crate) fn take_mob_news(
    mut spawned: MessageReader<MobSpawned>,
    mut swung: MessageReader<MobSwung>,
    mut damaged: MessageReader<Damaged>,
    targets: Query<(&MotionId, &Body)>,
    mut swingers: Query<
        (
            &MotionId,
            &mut MobSwing,
            Option<&ActiveEffects>,
            Option<&Dying>,
        ),
        With<Body>,
    >,
    clock: Res<BirthClock>,
    mut news: ResMut<MobNews>,
) {
    let news = &mut *news;
    news.spawned.extend(spawned.read().map(|spawned| Newborn {
        entity: spawned.entity,
        entries: Vec::new(),
    }));
    for struck in damaged.read() {
        let Ok((id, state)) = targets.get(struck.target) else {
            continue;
        };
        let tile = TileKey::at(state.state().position);
        let subject = Subject {
            id: id.0,
            entity: struck.target,
        };
        let mut signal = |signal: Option<MobSignal>| {
            let order = news.strikes.len();
            news.strikes.push(Strike {
                subject,
                order,
                tile,
                signal,
            });
        };
        let full = struck.report.outcome == HitOutcome::Full;
        if full {
            signal(Some(MobSignal::Hurt {
                damage_type: struck.source.damage_type,
            }));
        }
        if struck.report.died {
            signal(Some(MobSignal::Died));
        }
        if !full && !struck.report.died {
            signal(None);
        }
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
