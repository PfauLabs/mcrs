use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_worldgen_feature::placer::{StateMask, WorldGenVolume};
use mcrs_voxel::BlockPos;

use crate::placer_math::holds;

pub fn reorient<W: WorldGenVolume>(
    chest_facing: &[VoxelId; 4],
    chest_states: &StateMask,
    volume: &W,
    pos: BlockPos,
) -> VoxelId {
    let [north, ..] = *chest_facing;
    let chest = |facing: usize| chest_facing.get(facing).copied().unwrap_or(north);
    let mut only_solid = None;
    for (index, side) in Direction::HORIZONTAL.iter().enumerate() {
        let state = volume.get(pos + side.normal());
        if holds(chest_states, state) {
            return north;
        }
        if holds(&volume.world().solid_render, state) {
            if only_solid.is_some() {
                only_solid = None;
                break;
            }
            only_solid = Some(index);
        }
    }
    if let Some(index) = only_solid {
        return chest((index + 2) % 4);
    }
    let solid_render = |facing: usize| {
        Direction::HORIZONTAL
            .get(facing)
            .is_some_and(|side| volume.holds(&volume.world().solid_render, pos + side.normal()))
    };
    let mut facing = 0;
    if solid_render(facing) {
        facing = (facing + 2) % 4;
    }
    if solid_render(facing) {
        facing = (facing + 1) % 4;
    }
    if solid_render(facing) {
        facing = (facing + 2) % 4;
    }
    chest(facing)
}
