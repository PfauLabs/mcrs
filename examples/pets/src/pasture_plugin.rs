use bevy_app::App;
use bevy_ecs::observer::On;
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;
use mcrs_minecraft_engine_mob_navigation::PathOrderRequest;
use mcrs_minecraft_mob_view::PathTarget;
use mcrs_voxel::BlockPos;

use crate::SPAWN;

const PASTURE_BLOCKS: f64 = 16.0;

/// Sends a walk to a block far from the spawn point back to the spawn point, whoever orders it.
pub(crate) fn pasture_plugin(app: &mut App) {
    app.add_dimension_plugin(|dimension: &mut App| {
        dimension.add_observer(stay_in_pasture);
    });
}

fn stay_in_pasture(mut request: On<PathOrderRequest>) {
    if let PathTarget::Block(block) = request.order.target
        && block.as_dvec3().distance(SPAWN) > PASTURE_BLOCKS
    {
        // The orderer keeps its `OrderId`. `cancelled = true` would stop the mob instead.
        request.event_mut().order.target = PathTarget::Block(BlockPos::from(SPAWN));
    }
}
