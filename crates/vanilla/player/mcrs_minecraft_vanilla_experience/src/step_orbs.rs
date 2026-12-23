use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::MessageWriter;
use bevy_ecs::query::{With, Without};
use bevy_ecs::system::{Commands, Local, Populated, Query};
use glam::DVec3;
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_engine_damage::{Dying, Health};
use mcrs_minecraft_engine_entity::{Player, Transform};
use mcrs_minecraft_engine_entity_motion::Body;
use mcrs_minecraft_engine_entity_motion_state::{BodyRequest, BodyWrite};
use mcrs_minecraft_engine_player_state::PlayerBody;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_game_mode::{GameMode, PlayerGameMode};
use mcrs_minecraft_motion_state::Age;

use crate::orb::ExperienceOrb;

const FOLLOW_RANGE: f64 = 8.0;
const FOLLOW_RANGE_SQ: f64 = FOLLOW_RANGE * FOLLOW_RANGE;
const PULL_STRENGTH: f64 = 0.1;
const ORB_SIZE: f32 = 0.5;
const MERGE_INTERVAL: u32 = 20;
const MERGE_EXPAND: f64 = 0.5;

type AttractPlayer<'a> = (
    Entity,
    &'a Transform,
    PlayerBody,
    Option<&'a PlayerGameMode>,
    Option<&'a Health>,
    Option<&'a Dying>,
);

pub(crate) fn attract_orbs(
    mut orbs: Populated<(Entity, &mut ExperienceOrb, &Body)>,
    players: Query<AttractPlayer<'static>, With<Player>>,
    mut bodies: MessageWriter<BodyRequest>,
) {
    for (orb_entity, orb, body) in &mut orbs {
        let orb_pos = body.state().position;
        let kept = orb.followed.filter(|&target| {
            let Ok((_, transform, _, mode, health, dying)) = players.get(target) else {
                return false;
            };
            dying.is_none()
                && health.is_none_or(Health::has_health)
                && mode.is_none_or(|mode| mode.0 != GameMode::Spectator)
                && orb_pos.distance_squared(transform.translation) <= FOLLOW_RANGE_SQ
        });
        let followed = kept.or_else(|| {
            let mut best: Option<(Entity, f64)> = None;
            for (entity, transform, _, mode, health, dying) in &players {
                if mode.is_some_and(|mode| mode.0 == GameMode::Spectator) {
                    continue;
                }
                if dying.is_some() || health.is_some_and(|health| !health.has_health()) {
                    continue;
                }
                let dist_sq = orb_pos.distance_squared(transform.translation);
                if dist_sq >= FOLLOW_RANGE_SQ {
                    continue;
                }
                if best.is_none_or(|(_, best_dist)| dist_sq < best_dist) {
                    best = Some((entity, dist_sq));
                }
            }
            best.map(|(entity, _)| entity)
        });
        orb.map_unchanged(|orb| &mut orb.followed)
            .set_if_neq(followed);
        let Some(target) = followed else {
            continue;
        };
        let Ok((_, transform, body_shape, _, _, _)) = players.get(target) else {
            continue;
        };
        let aim = DVec3::new(
            transform.translation.x,
            transform.translation.y + f64::from(body_shape.dimensions().eye_height) * 0.5,
            transform.translation.z,
        );
        let delta = aim - orb_pos;
        let length = delta.length();
        if length <= f64::EPSILON {
            continue;
        }
        let scale = 1.0 - length / FOLLOW_RANGE;
        if scale > 0.0 {
            let impulse = delta / length * (scale * scale * PULL_STRENGTH);
            bodies.write(BodyRequest::new(orb_entity, BodyWrite::Impulse(impulse)));
        }
    }
}

pub(crate) fn tick_and_merge_orbs(
    mut orbs: Query<(Entity, &EntityUuid, &mut ExperienceOrb, &Body, &mut Age)>,
    mut candidates: Local<Vec<(EntityUuid, Entity, i16, u8, u32, DVec3, u32, bool)>>,
    mut commands: Commands,
) {
    candidates.clear();
    for (entity, uuid, mut orb, body, age) in &mut orbs {
        orb.tick_count = orb.tick_count.wrapping_add(1);
        candidates.push((
            *uuid,
            entity,
            orb.value,
            orb.merge_group,
            orb.tick_count,
            body.state().position,
            age.get(),
            false,
        ));
    }
    candidates.sort_unstable_by_key(|entry| entry.0);
    for i in 0..candidates.len() {
        let Some(&(_, keeper, value, group, tick_count, pos, keeper_age, keeper_removed)) =
            candidates.get(i)
        else {
            continue;
        };
        if tick_count % MERGE_INTERVAL != 1 || keeper_removed {
            continue;
        }
        let search = Aabb::of_body(pos, ORB_SIZE, ORB_SIZE).inflate(DVec3::splat(MERGE_EXPAND));
        let mut gained = 0_i32;
        let mut min_age = keeper_age;
        for j in 0..candidates.len() {
            if i == j {
                continue;
            }
            let Some(&(_, other, other_value, other_group, _, other_pos, _, other_removed)) =
                candidates.get(j)
            else {
                continue;
            };
            if other_value != value || other_group != group || other_removed {
                continue;
            }
            if !search.intersects(&Aabb::of_body(other_pos, ORB_SIZE, ORB_SIZE)) {
                continue;
            }
            let Ok((_, _, other_orb, _, other_age)) = orbs.get(other) else {
                continue;
            };
            gained = gained.saturating_add(other_orb.count);
            min_age = min_age.min(other_age.get());
            if let Some(entry) = candidates.get_mut(j) {
                entry.7 = true;
            }
            commands.entity(other).despawn();
        }
        if gained > 0
            && let Ok((_, _, mut orb, _, mut age)) = orbs.get_mut(keeper)
        {
            orb.count = orb.count.saturating_add(gained);
            *age = Age::new(min_age);
        }
    }
}

pub(crate) fn expire_orphan_orbs(
    orbs: Query<(Entity, &ExperienceOrb), Without<Body>>,
    mut commands: Commands,
) {
    for (entity, orb) in &orbs {
        if orb.count <= 0 {
            commands.entity(entity).despawn();
        }
    }
}
