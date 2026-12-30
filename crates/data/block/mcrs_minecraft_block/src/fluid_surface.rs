use crate::definition::{BlockDefinitions, FluidState};
use glam::{DVec3, IVec3};
use mcrs_minecraft_block_key::fluid_keys::Fluid;
use mcrs_minecraft_core::Direction;
use mcrs_voxel::{BlockPos, BlockStateId};

const FLUID_BOX_INSET: f64 = 0.001;
const LOADED_MARGIN: f64 = 1.0;

#[must_use]
pub fn fluid_height(defs: &BlockDefinitions, fluid: FluidState, above: BlockStateId) -> f64 {
    let same_above = defs
        .state(above)
        .fluid
        .is_some_and(|other| other.fluid == fluid.fluid);
    if (fluid.source && defs.full_faces(above).contains(Direction::Down)) || same_above {
        1.0
    } else {
        f64::from(fluid.level) / 9.0
    }
}

pub fn camera_in_water(
    defs: &BlockDefinitions,
    camera: DVec3,
    read: impl Fn(BlockPos) -> Option<BlockStateId>,
) -> bool {
    water_surface(defs, BlockPos::from(camera), &read).is_some_and(|surface| camera.y < surface)
}

pub fn entity_in_water(
    defs: &BlockDefinitions,
    min: DVec3,
    max: DVec3,
    read: impl Fn(BlockPos) -> Option<BlockStateId>,
) -> bool {
    let (min, max) = (min + FLUID_BOX_INSET, max - FLUID_BOX_INSET);
    let (first, last) = (BlockPos::from(min), BlockPos::from(max));
    (first.y..=last.y)
        .flat_map(|y| (first.z..=last.z).map(move |z| (y, z)))
        .flat_map(|(y, z)| (first.x..=last.x).map(move |x| BlockPos::new(x, y, z)))
        .find(|&cell| water_surface(defs, cell, &read).is_some_and(|surface| surface >= min.y))
        .is_some_and(|cell| surroundings_loaded(min, max, cell.y, &read))
}

pub fn boat_passenger_in_water(
    defs: &BlockDefinitions,
    (min, max): (DVec3, DVec3),
    (boat_min, boat_max): (DVec3, DVec3),
    read: impl Fn(BlockPos) -> Option<BlockStateId>,
) -> bool {
    let boat_under_water = entity_in_water(
        defs,
        boat_min.with_y(boat_max.y),
        boat_max.with_y(boat_max.y + 2.0 * FLUID_BOX_INSET),
        &read,
    );
    if boat_under_water {
        return entity_in_water(defs, min, max, read);
    }
    let bottom = min.y.max(boat_max.y - FLUID_BOX_INSET);
    bottom + 2.0 * FLUID_BOX_INSET < max.y && entity_in_water(defs, min.with_y(bottom), max, read)
}

pub fn eyes_in_water(
    defs: &BlockDefinitions,
    eye: DVec3,
    entity_width: f32,
    read: impl Fn(BlockPos) -> Option<BlockStateId>,
) -> bool {
    let cell = BlockPos::from(eye);
    let reach = f64::from(entity_width) / 2.0 - FLUID_BOX_INSET;
    [cell, cell - IVec3::Y]
        .into_iter()
        .any(|cell| water_surface(defs, cell, &read).is_some_and(|surface| eye.y <= surface))
        && surroundings_loaded(eye - reach, eye + reach, cell.y, &read)
}

fn surroundings_loaded(
    min: DVec3,
    max: DVec3,
    y: i32,
    read: &impl Fn(BlockPos) -> Option<BlockStateId>,
) -> bool {
    let first = BlockPos::from(min - LOADED_MARGIN);
    let last = BlockPos::from(max + LOADED_MARGIN);
    [
        (first.x, first.z),
        (first.x, last.z),
        (last.x, first.z),
        (last.x, last.z),
    ]
    .into_iter()
    .all(|(x, z)| read(BlockPos::new(x, y, z)).is_some())
}

fn water_surface(
    defs: &BlockDefinitions,
    cell: BlockPos,
    read: &impl Fn(BlockPos) -> Option<BlockStateId>,
) -> Option<f64> {
    let water = defs
        .state(read(cell)?)
        .fluid
        .filter(|held| held.fluid == Fluid::Water.id())?;
    let above = read(cell + IVec3::Y).unwrap_or(BlockStateId::AIR);
    Some(f64::from(cell.y) + fluid_height(defs, water, above))
}
