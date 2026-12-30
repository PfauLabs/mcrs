use mcrs_minecraft_chunk::VoxelPalette;
use mcrs_voxel::{BlockStateId, SectionPos};

pub type SectionStates = VoxelPalette<BlockStateId, { SectionPos::SIZE }>;

#[cfg(test)]
pub(crate) fn air_section() -> mcrs_minecraft_chunk::ChunkBlocks {
    mcrs_minecraft_chunk::ChunkBlocks::new(SectionStates::homogeneous(BlockStateId::AIR))
}
