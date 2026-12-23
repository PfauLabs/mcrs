use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::MessageReader;
use bevy_ecs::query::Added;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::{Commands, Local, Populated, Query};
use glam::DVec3;
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_engine_dimension::EntityBirths;
use mcrs_minecraft_engine_entity_motion::{Body, BodyStart, spawn_server_body};
use mcrs_minecraft_engine_entity_motion_replication::Appearance;
use mcrs_minecraft_engine_entity_motion_state::MotionId;
use mcrs_minecraft_entity_key::{BirthSequences, KeyedStream};
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_motion_state::{Age, BodyState};
use mcrs_minecraft_replication::SpawnLook;

use crate::experience_math::split_value_into;
use crate::orb::{ExperienceOrb, ExperienceOrbValue, ExperienceSpawnRequest};

const ORB_SIZE: f32 = 0.5;
const MERGE_GROUPS: u64 = 40;
const SPAWN_OFFSET: f64 = 0.25;

#[derive(Resource, Default)]
pub(crate) struct OrbSpawnSequence(u64);

#[cfg_attr(mcrs_lint, mcrs::alloc_sites(1))]
pub(crate) fn spawn_experience_orbs(
    mut requests: MessageReader<ExperienceSpawnRequest>,
    mut existing: Query<(Entity, &mut ExperienceOrb, &Body, &mut Age)>,
    births: EntityBirths,
    mut sequences: Local<BirthSequences>,
    mut spawn_seq: Local<OrbSpawnSequence>,
    mut parts: Local<Vec<i32>>,
    mut commands: Commands,
) {
    for request in requests.read() {
        if request.amount <= 0 {
            continue;
        }
        if request.split {
            split_value_into(request.amount, &mut parts);
        } else {
            parts.clear();
            parts.push(request.amount);
        }
        let around = Aabb::new(
            request.position - DVec3::splat(0.5),
            request.position + DVec3::splat(0.5),
        );
        for &part in &parts {
            let value = part.clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16;
            let key = births.born(
                &request.source,
                sequences.next(births.tick(), &request.source),
            );
            let stream = KeyedStream::new(&key, births.tick().wrapping_add(spawn_seq.0));
            spawn_seq.0 = spawn_seq.0.wrapping_add(1);
            let group = (stream.unit(10) * MERGE_GROUPS as f64) as u8;
            if let Some((_, mut orb, _, mut age)) = existing.iter_mut().find(|(_, orb, body, _)| {
                orb.merge_group == group
                    && orb.value == value
                    && Aabb::of_body(body.state().position, ORB_SIZE, ORB_SIZE).intersects(&around)
            }) {
                orb.count = orb.count.saturating_add(1);
                *age = Age::new(0);
                continue;
            }
            let mut velocity = DVec3::new(
                (stream.unit(0) * 2.0 - 1.0) * 0.2,
                stream.unit(1) * 0.4,
                (stream.unit(2) * 2.0 - 1.0) * 0.2,
            );
            let direction = request.direction;
            if direction != DVec3::ZERO && direction.dot(velocity) < 0.0 {
                velocity = -velocity;
            }
            let position = if direction != DVec3::ZERO {
                request.position + direction.normalize() * SPAWN_OFFSET
            } else {
                request.position
            };
            let body = BodyState {
                position,
                velocity,
                ..BodyState::default()
            };
            let entity = commands
                .spawn((
                    Age::new(0),
                    Appearance {
                        look: SpawnLook::Custom { data: 0 },
                    },
                    ExperienceOrbValue(value),
                    ExperienceOrb {
                        value,
                        count: 1,
                        merge_group: group,
                        tick_count: 0,
                        followed: None,
                    },
                ))
                .id();
            spawn_server_body(
                commands.entity(entity),
                key,
                EntityType::ExperienceOrb,
                BodyStart::new(body),
            );
        }
    }
}

pub(crate) fn assign_orb_merge_groups(
    mut orbs: Populated<(&MotionId, &mut ExperienceOrb), Added<MotionId>>,
) {
    for (id, orb) in &mut orbs {
        let next = (id.0.0 % MERGE_GROUPS) as u8;
        orb.map_unchanged(|orb| &mut orb.merge_group)
            .set_if_neq(next);
    }
}
