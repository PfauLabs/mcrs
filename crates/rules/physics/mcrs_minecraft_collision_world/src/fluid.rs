use mcrs_minecraft_collision_shape::BubbleColumnKind;
use mcrs_minecraft_collision_shape::CollisionTable;
use mcrs_minecraft_collision_shape::FluidKind;
use mcrs_voxel::BlockPos;

use crate::CollisionWorld;
use crate::state_at;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FluidSample {
    pub kind: FluidKind,
    pub level: u8,
    pub source: bool,
    pub surface_height: f32,
    pub bubble_column: Option<BubbleColumnKind>,
}

#[must_use]
pub fn fluid_from_table<W: CollisionWorld>(
    world: &W,
    table: &CollisionTable,
    pos: BlockPos,
) -> Option<FluidSample> {
    let fluid = table.state(state_at(world, pos)).fluid;
    let kind = fluid.kind()?;
    let above = table
        .state(state_at(
            world,
            BlockPos::new(pos.x, pos.y.saturating_add(1), pos.z),
        ))
        .fluid;
    let surface_height = if above.kind() == Some(kind) {
        1.0
    } else {
        fluid.own_height()
    };
    Some(FluidSample {
        kind,
        level: fluid.level(),
        source: fluid.is_source(),
        surface_height,
        bubble_column: fluid.bubble_column(),
    })
}

#[must_use]
pub fn fluid_at<W: CollisionWorld>(
    world: &W,
    table: &CollisionTable,
    pos: BlockPos,
) -> Option<FluidSample> {
    fluid_from_table(world, table, pos).or_else(|| world.fluid_at(pos))
}
