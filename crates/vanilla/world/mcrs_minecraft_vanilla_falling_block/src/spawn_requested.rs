use bevy_ecs::message::Message;
use bevy_ecs::message::Messages;
use bevy_ecs::system::Commands;
use bevy_ecs::system::EntityCommands;
use bevy_ecs::system::Local;
use bevy_ecs::system::Res;
use bevy_ecs::system::ResMut;
use glam::DVec3;
use mcrs_minecraft_engine_entity::EntityIndex;
use mcrs_minecraft_engine_entity_motion::{BodyStart, spawn_server_entity};
use mcrs_minecraft_engine_entity_motion_replication::Appearance;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_falling_block::Fall;
use mcrs_minecraft_motion_state::BodyState;
use mcrs_minecraft_replication::SpawnLook;
use mcrs_voxel::BlockPos;
use rustc_hash::FxHashSet;

use crate::Falling;

#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct FallingBlockSpawnRequest {
    pub falling_block: Fall,
    pub position: DVec3,
    pub age: i32,
    pub key: EntityUuid,
}

pub(crate) fn spawn_requested(
    mut requests: ResMut<Messages<FallingBlockSpawnRequest>>,
    index: Res<EntityIndex>,
    mut requested: Local<FxHashSet<EntityUuid>>,
    mut commands: Commands,
) {
    requested.clear();
    for request in requests.drain() {
        let uuid = request.key.as_u128();
        if !request.position.is_finite() {
            tracing::warn!(uuid, "the position is not finite; the spawn is refused");
            continue;
        }
        let held = index.get(request.key).is_some();
        if held || !requested.insert(request.key) {
            tracing::warn!(
                uuid,
                "an entity with this UUID exists; the spawn is refused"
            );
            continue;
        }
        make_falling_block(commands.spawn_empty(), &request);
    }
}

pub(crate) fn make_falling_block(mut entity: EntityCommands, request: &FallingBlockSpawnRequest) {
    let falling_block = request.falling_block;
    entity.insert((
        Falling {
            fall: falling_block,
            start_age: request.age,
        },
        Appearance {
            look: SpawnLook::FallingBlock {
                state: falling_block.carried,
                start: BlockPos::from(falling_block.start),
            },
        },
    ));
    let body = BodyState {
        position: request.position,
        ..BodyState::default()
    };
    spawn_server_entity(
        entity,
        request.key,
        EntityType::FallingBlock,
        BodyStart::new(body),
    );
}
