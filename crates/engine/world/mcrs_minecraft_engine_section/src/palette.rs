use mcrs_minecraft_chunk::VoxelPalette;
use mcrs_minecraft_chunk::voxel_palette::BlockPalette;
use mcrs_voxel::{BlockStateId, SectionPos};

pub type SectionStates = VoxelPalette<BlockStateId, { SectionPos::SIZE }>;

use mcrs_minecraft_chunk::ChunkBlocks;

pub fn section_states(blocks: &BlockPalette, state_count: usize) -> SectionStates {
    VoxelPalette(
        blocks
            .0
            .map(|voxel| BlockStateId::checked(voxel.0, state_count).unwrap_or(BlockStateId::AIR)),
    )
}

pub fn air_section() -> ChunkBlocks {
    ChunkBlocks::new(SectionStates::homogeneous(BlockStateId::AIR))
}
