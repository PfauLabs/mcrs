use crate::section::{Biomes, Blocks};
use crate::{PalettedContainer, SectionKind};
use mcrs_voxel::{BlockStateId, SectionPos};
use std::sync::Arc;

pub type SectionStates = PalettedContainer<BlockStateId, { SectionPos::SIZE }>;

#[derive(Clone, Debug)]
pub struct ChunkBlocks(Arc<SectionStates>);

impl std::ops::Deref for ChunkBlocks {
    type Target = SectionStates;

    fn deref(&self) -> &SectionStates {
        &self.0
    }
}

impl ChunkBlocks {
    pub fn new(states: SectionStates) -> Self {
        Self(Arc::new(states))
    }

    pub fn make_mut(&mut self) -> &mut SectionStates {
        Arc::make_mut(&mut self.0)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Hash, Debug)]
pub struct VoxelId(pub u16);

impl VoxelId {
    pub const UNLOADED: Self = Self(u16::MAX);
    pub const OUTSIDE: Self = Self(u16::MAX - 1);
}

impl From<u16> for VoxelId {
    #[inline]
    fn from(id: u16) -> Self {
        VoxelId(id)
    }
}

impl From<mcrs_voxel::BlockStateId> for VoxelId {
    #[inline]
    fn from(id: mcrs_voxel::BlockStateId) -> Self {
        VoxelId(id.number())
    }
}

impl From<VoxelId> for u16 {
    #[inline]
    fn from(id: VoxelId) -> Self {
        id.0
    }
}

impl std::ops::Deref for VoxelId {
    type Target = u16;

    #[inline]
    fn deref(&self) -> &u16 {
        &self.0
    }
}

pub type BlockPalette = PalettedContainer<VoxelId, { SectionPos::SIZE }>;
pub type BiomePalette = PalettedContainer<u8, { SectionPos::SIZE }>;

pub fn section_states(blocks: &BlockPalette, state_count: usize) -> SectionStates {
    blocks.map(|voxel| BlockStateId::checked(voxel.0, state_count).unwrap_or(BlockStateId::AIR))
}

const _: () = assert!(SectionPos::SIZE == 1 << Blocks::AXIS_BITS);
const _: () = assert!(SectionPos::SIZE == 1 << Biomes::AXIS_BITS);
