use bevy_ecs::message::MessageReader;
use bevy_ecs::system::If;
use bevy_ecs::system::Res;
use bevy_ecs::system::ResMut;
use mcrs_minecraft_collision_query::Tables;
use mcrs_minecraft_core::Baked;
use mcrs_minecraft_engine_block_update::BlockPlaced;
use mcrs_minecraft_mob_control::ShapeChanges;
use mcrs_voxel::BlockStateId;

pub(crate) fn collect_shape_changes(
    mut placed: MessageReader<BlockPlaced>,
    If(tables): If<Res<Baked<Tables>>>,
    mut changes: ResMut<ShapeChanges>,
) {
    let table = &tables.collision;
    let shape = |state: BlockStateId| table.shape_without_context(table.state(state).class);
    changes.add(
        placed
            .read()
            .filter(|block| shape(block.old_state) != shape(block.new_state))
            .map(|block| block.block_pos),
    );
}

pub(crate) fn shapes_changed(changes: Res<ShapeChanges>) -> bool {
    !changes.is_empty()
}

pub(crate) fn forget_shape_changes(mut changes: ResMut<ShapeChanges>) {
    changes.clear();
}
