use bevy_ecs::entity::Entity;
use bevy_ecs::message::MessageWriter;
use bevy_ecs::query::With;
use bevy_ecs::system::Commands;
use bevy_ecs::system::Local;
use bevy_ecs::system::Query;
use bevy_ecs::system::Single;
use mcrs_minecraft_core::BlockStateNumber;
use mcrs_minecraft_engine_block_update::BlockSetRequest;
use mcrs_minecraft_engine_dimension::{Dimension, EntityBirths};
use mcrs_minecraft_engine_entity_motion::{LifelessStart, StartKind, spawn_server_body};
use mcrs_minecraft_engine_entity_motion_replication::Appearance;
use mcrs_minecraft_entity::EntityTypeData;
use mcrs_minecraft_entity_key::BirthSequences;
use mcrs_minecraft_entity_key::BirthSource;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_motion_state::Age;
use mcrs_minecraft_motion_state::BodyState;
use mcrs_minecraft_replication::SpawnLook;
use mcrs_voxel::BlockPos;

use crate::Falling;
use crate::PendingFall;

pub(crate) fn begin_falls(
    mut commands: Commands,
    pending: Query<(Entity, &PendingFall)>,
    dimension: Single<Entity, With<Dimension>>,
    births: EntityBirths,
    mut sequences: Local<BirthSequences>,
    mut blocks: MessageWriter<BlockSetRequest>,
) {
    if let Err(error) = StartKind::Lifeless.check(EntityType::FallingBlock) {
        tracing::error!(%error, "a falling block keeps its block");
        return;
    }
    for (entity, PendingFall(start)) in &pending {
        let falling_block = start.falling_block;
        let pos = BlockPos::from(falling_block.start);
        blocks.write(BlockSetRequest::set(*dimension, pos, start.leftover));
        let source = BirthSource::Block(pos);
        let key = births.born(&source, sequences.next(births.tick(), &source));
        let body = BodyState {
            position: start.position,
            ..BodyState::default()
        };
        let mut fall = commands.entity(entity);
        fall.remove::<PendingFall>().insert((
            Age::new(0),
            Falling(falling_block),
            Appearance {
                kind: &EntityTypeData::FALLING_BLOCK,
                look: SpawnLook::FallingBlock {
                    state: BlockStateNumber(falling_block.carried.number()),
                    start: pos,
                },
            },
        ));
        if let Err(error) = spawn_server_body(
            fall,
            key,
            EntityType::FallingBlock,
            LifelessStart::new(body),
        ) {
            tracing::error!(%error, "a falling block gets no body");
        }
    }
}
