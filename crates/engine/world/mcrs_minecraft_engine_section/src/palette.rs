use mcrs_minecraft_chunk::VoxelPalette;
use mcrs_voxel::{BlockStateId, SectionPos};

pub type SectionStates = VoxelPalette<BlockStateId, { SectionPos::SIZE }>;

use mcrs_minecraft_chunk::ChunkBlocks;

pub fn air_section() -> ChunkBlocks {
    ChunkBlocks::new(SectionStates::homogeneous(BlockStateId::AIR))
}
