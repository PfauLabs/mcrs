use bevy_ecs::message::MessageReader;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::If;
use bevy_ecs::system::Res;
use bevy_ecs::system::ResMut;
use mcrs_minecraft_collision_query::Tables;
use mcrs_minecraft_core::Baked;
use mcrs_minecraft_engine_block_update::BlockPlaced;
use mcrs_voxel::BlockPos;
use mcrs_voxel::BlockStateId;

#[derive(Resource, Debug, Default)]
pub(crate) struct ShapeChanges(pub(crate) Vec<BlockPos>);

pub(crate) fn collect_shape_changes(
    mut placed: MessageReader<BlockPlaced>,
    If(tables): If<Res<Baked<Tables>>>,
    mut changes: ResMut<ShapeChanges>,
) {
    let table = &tables.collision;
    let shape = |state: BlockStateId| table.shape_without_context(table.state(state).class);
    changes.0.extend(
        placed
            .read()
            .filter(|block| shape(block.old_state) != shape(block.new_state))
            .map(|block| block.block_pos),
    );
    changes.0.sort_unstable_by_key(|at| (at.x, at.y, at.z));
    changes.0.dedup();
}

pub(crate) fn shapes_changed(changes: Res<ShapeChanges>) -> bool {
    !changes.0.is_empty()
}

pub(crate) fn forget_shape_changes(mut changes: ResMut<ShapeChanges>) {
    changes.0.clear();
}
