use mcrs_minecraft_block::StateMask;
use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_worldgen_feature::placer::{Site, WorldGenVolume};
use mcrs_voxel::BlockPos;

pub fn reorient<W: WorldGenVolume, R>(
    chest_facing: &[VoxelId; 4],
    chest_states: &StateMask,
    site: &mut Site<'_, W, R>,
    pos: BlockPos,
) -> VoxelId {
    let [north, ..] = *chest_facing;
    let chest = |facing: usize| chest_facing.get(facing).copied().unwrap_or(north);
    let mut only_solid = None;
    for (index, side) in Direction::HORIZONTAL.iter().enumerate() {
        let state = site.get(pos + side.normal());
        if chest_states.contains(state.0 as usize) {
            return north;
        }
        if site.states.solid_render.contains(state.0 as usize) {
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
    let mut solid_render = |facing: usize| {
        Direction::HORIZONTAL.get(facing).is_some_and(|side| {
            let state = site.get(pos + side.normal());
            site.states.solid_render.contains(state.0 as usize)
        })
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
