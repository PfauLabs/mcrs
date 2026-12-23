use bevy_ecs::entity::Entity;
use bevy_ecs::message::MessageWriter;
use bevy_ecs::query::{With, Without};
use bevy_ecs::system::{Commands, Local, Populated, Query, Res, ResMut};
use glam::DVec3;
use mcrs_engine_tile_delta::EntityEvent;
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_engine_damage::{Dying, Health};
use mcrs_minecraft_engine_entity::{Player, Transform};
use mcrs_minecraft_engine_entity_motion::Body;
use mcrs_minecraft_engine_entity_motion_replication::PublishedTile;
use mcrs_minecraft_engine_entity_motion_state::MotionId;
use mcrs_minecraft_engine_player_state::{PlayerBody, player_network_id};
use mcrs_minecraft_engine_session::Owner;
use mcrs_minecraft_engine_shared::TileEvents;
use mcrs_minecraft_engine_tick::BirthClock;
use mcrs_minecraft_entity_key::{EntityId, EntityUuid, KeyedStream};
use mcrs_minecraft_game_mode::{GameMode, PlayerGameMode};
use mcrs_minecraft_replication::{MobReport, MobSignal};

use crate::orb::{ExperienceAward, ExperienceOrb, ExperienceTakeDelay};

const ORB_SIZE: f32 = 0.5;
const PICKUP_EXPAND_XZ: f64 = 1.0;
const PICKUP_EXPAND_Y: f64 = 0.5;
const TAKE_DELAY_TICKS: u8 = 2;

type CollectorPlayer<'a> = (
    Entity,
    &'a Owner,
    &'a EntityUuid,
    &'a Transform,
    PlayerBody,
    Option<&'a PlayerGameMode>,
    Option<&'a Health>,
    &'a mut ExperienceTakeDelay,
);

pub(crate) fn tick_take_delays(mut delays: Populated<&mut ExperienceTakeDelay, With<Player>>) {
    for mut delay in &mut delays {
        if delay.0 > 0 {
            delay.0 -= 1;
        }
    }
}

pub(crate) fn collect_orbs(
    mut players: Populated<CollectorPlayer<'static>, (With<Player>, Without<Dying>)>,
    mut orbs: Query<(
        Entity,
        &EntityUuid,
        &MotionId,
        &PublishedTile,
        &Body,
        &mut ExperienceOrb,
    )>,
    clock: Option<Res<BirthClock>>,
    mut events: ResMut<TileEvents>,
    mut awards: MessageWriter<ExperienceAward>,
    mut choices: Local<Vec<(EntityUuid, Entity)>>,
    mut commands: Commands,
) {
    let tick = clock.map_or(0, |clock| clock.0);
    for (player, &Owner(session), uuid, transform, body, mode, health, mut delay) in &mut players {
        if delay.0 > 0 {
            continue;
        }
        if mode.is_some_and(|mode| mode.0 == GameMode::Spectator)
            || health.is_some_and(|health| !health.has_health())
        {
            continue;
        }
        let dims = body.dimensions();
        let raw = Aabb::of_body(transform.translation, dims.width, dims.height);
        let pickup = Aabb::new(
            raw.min - DVec3::new(PICKUP_EXPAND_XZ, PICKUP_EXPAND_Y, PICKUP_EXPAND_XZ),
            raw.max + DVec3::new(PICKUP_EXPAND_XZ, PICKUP_EXPAND_Y, PICKUP_EXPAND_XZ),
        );
        choices.clear();
        for (orb_entity, orb_uuid, _, published, orb_body, orb) in &orbs {
            if orb.count > 0
                && published.tile().is_some()
                && pickup.intersects(&Aabb::of_body(
                    orb_body.state().position,
                    ORB_SIZE,
                    ORB_SIZE,
                ))
            {
                choices.push((*orb_uuid, orb_entity));
            }
        }
        if choices.is_empty() {
            continue;
        }
        choices.sort_unstable_by_key(|entry| entry.0);
        let stream = KeyedStream::new(uuid, tick);
        let index = (stream.unit(0) * choices.len() as f64) as usize;
        let Some(&(_, chosen)) = choices.get(index).or_else(|| choices.last()) else {
            continue;
        };
        let Ok((orb_entity, _, motion_id, published, _, mut orb)) = orbs.get_mut(chosen) else {
            continue;
        };
        let Some(tile) = published.tile() else {
            continue;
        };
        delay.0 = TAKE_DELAY_TICKS;
        awards.write(ExperienceAward {
            player,
            points: i32::from(orb.value),
        });
        let collector = EntityId(u64::from(player_network_id(session) as u32));
        events.push(
            tile,
            motion_id.0,
            EntityEvent::Data(
                MobReport::Signal(MobSignal::Taken {
                    collector,
                    amount: 1,
                })
                .into(),
            ),
        );
        orb.count -= 1;
        if orb.count <= 0 {
            commands.entity(orb_entity).despawn();
        }
    }
}
