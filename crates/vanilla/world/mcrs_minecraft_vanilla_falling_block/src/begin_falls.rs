use bevy_ecs::entity::Entity;
use bevy_ecs::query::With;
use bevy_ecs::system::Commands;
use bevy_ecs::system::In;
use bevy_ecs::system::Local;
use bevy_ecs::system::Query;
use bevy_ecs::system::Single;
use mcrs_minecraft_engine_block::{BlockCommandsExt, BlockTurn};
use mcrs_minecraft_engine_dimension::{Dimension, EntityBirths};
use mcrs_minecraft_engine_section::WorldView;
use mcrs_minecraft_entity_key::BirthSource;
use mcrs_minecraft_volume::BlockVolume;
use mcrs_voxel::BlockPos;

use crate::FallingBlockSpawnRequest;
use crate::PendingFall;
use crate::spawn_requested::make_falling_block;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Beginning {
    cell: BlockPos,
    entity: Entity,
}

pub(crate) fn begin_falls(
    mut commands: Commands,
    pending: Query<(Entity, &PendingFall)>,
    mut ordered: Local<Vec<Beginning>>,
) {
    ordered.clear();
    ordered.extend(pending.iter().map(|(entity, pending)| Beginning {
        cell: BlockPos::from(pending.start.falling_block.start),
        entity,
    }));
    ordered.sort_unstable_by_key(|beginning| (beginning.cell.to_array(), beginning.entity));
    for Beginning { entity, .. } in &ordered {
        commands.run_system_cached_with(begin, *entity);
    }
}

fn begin(
    In(entity): In<Entity>,
    mut commands: Commands,
    pending: Query<&PendingFall>,
    dimension: Single<Entity, With<Dimension>>,
    world: WorldView,
    mut births: EntityBirths,
) {
    let Ok(&PendingFall { start, expected }) = pending.get(entity) else {
        return;
    };
    let falling_block = start.falling_block;
    let pos = BlockPos::from(falling_block.start);
    let found = world.get(*dimension).and_then(|view| view.block(pos).ok());
    if found != Some(expected) {
        commands.entity(entity).despawn();
        return;
    }
    if !start.position.is_finite() {
        tracing::warn!(
            ?pos,
            "the start position is not finite; the block does not fall"
        );
        commands.entity(entity).despawn();
        return;
    }
    commands.apply_blocks(BlockTurn::set(pos, start.leftover));
    let mut fall = commands.entity(entity);
    fall.remove::<PendingFall>();
    make_falling_block(
        fall,
        &FallingBlockSpawnRequest {
            falling_block,
            position: start.position,
            age: 0,
            key: births.born(&BirthSource::Block(pos)),
        },
    );
}
