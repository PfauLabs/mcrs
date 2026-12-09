use fixedbitset::FixedBitSet;
use glam::IVec3;
use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_random::Random;

pub fn holds(mask: &FixedBitSet, state: VoxelId) -> bool {
    mask.contains(state.0 as usize)
}

pub fn dist_manhattan(a: IVec3, b: IVec3) -> i32 {
    (a - b).abs().element_sum()
}

pub fn random_horizontal<R: Random>(rng: &mut R) -> Direction {
    Direction::HORIZONTAL
        .get(rng.next_i32_bound(4) as usize)
        .copied()
        .unwrap_or(Direction::North)
}
