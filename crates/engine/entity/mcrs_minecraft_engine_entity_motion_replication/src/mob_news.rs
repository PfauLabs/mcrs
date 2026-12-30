use bevy_ecs::entity::Entity;
use bevy_ecs::lifecycle::Add;
use bevy_ecs::message::MessageReader;
use bevy_ecs::observer::On;
use bevy_ecs::query::With;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use bevy_ecs::system::ResMut;
use mcrs_minecraft_damage::HitOutcome;
use mcrs_minecraft_engine_damage::Damaged;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_entity_motion::Contacts;
use mcrs_minecraft_engine_mob::Mob;
use mcrs_minecraft_engine_player_state::EntityTeleported;
use mcrs_minecraft_entity_key::TileKey;
use mcrs_minecraft_entity_kind::{ClientMotion, UpdateInterval};
use mcrs_minecraft_motion_state::{OnGround, Transform, Velocity};
use mcrs_minecraft_replication::MobSignal;
use mcrs_minecraft_replication::ReportedEntry;

use crate::subject::Subject;
use mcrs_minecraft_engine_entity_motion_state::MotionId;

#[derive(Resource, Debug, Default)]
pub(crate) struct MobNews {
    pub(crate) spawned: Vec<NewMob>,
    pub(crate) teleported: Vec<Entity>,
    pub(crate) strikes: Vec<Strike>,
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

pub(crate) fn note_spawn(mob: On<Add<Mob>>, mut news: ResMut<MobNews>) {
    news.spawned.push(NewMob {
        entity: mob.event().entity,
        entries: Vec::new(),
    });
}

pub(crate) fn note_teleport(
    teleported: On<EntityTeleported>,
    players: Query<(), With<Player>>,
    mut news: ResMut<MobNews>,
) {
    if !players.contains(teleported.entity) {
        news.teleported.push(teleported.entity);
    }
}

pub(crate) fn teleports_waiting(news: Res<MobNews>) -> bool {
    !news.teleported.is_empty()
}

pub(crate) fn take_mob_news(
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
    mut news: ResMut<MobNews>,
) {
    let news = &mut *news;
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
                look: transform.rotation.into(),
                on_ground: on_ground.0,
            },
        });
    }
    news.strikes
        .sort_unstable_by_key(|strike| (strike.subject, strike.order));
}
