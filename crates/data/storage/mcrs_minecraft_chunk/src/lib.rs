pub mod column_heights;
pub mod container;
pub mod light;
pub mod light_storage;
pub mod nibbles;
mod packed_array;
pub mod palette;
pub mod section;
pub mod voxel_palette;

pub use column_heights::ColumnHeights;
pub use container::{AbstractCube, HeterogeneousPaletteData, PalettedContainer};
pub use light::{BlockLight, LightLayer, SkyLight};
pub use light_storage::LightStorage;
pub use nibbles::SectionNibbles;
pub use packed_array::{DataLength, PackedArray, RemapError};
pub use voxel_palette::{SharedVoxelPalette, VoxelPalette};

pub type ChunkBlocks =
    SharedVoxelPalette<mcrs_voxel::BlockStateId, { mcrs_voxel::SectionPos::SIZE }>;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Hash, Debug)]
pub struct VoxelId(pub u16);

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

pub trait SectionKind {
    const AXIS_BITS: u32;
    const MIN_INDIRECT_BITS: u32;

    const SIZE: usize = 1 << Self::AXIS_BITS;
    const ENTRY_COUNT: usize = 1 << (3 * Self::AXIS_BITS);

    #[inline]
    fn index(x: usize, y: usize, z: usize) -> usize {
        (y << Self::AXIS_BITS | z) << Self::AXIS_BITS | x
    }

    #[inline]
    fn storage_bits(palette_len: usize) -> u32 {
        match PackedArray::bits_for(palette_len) {
            0 => 0,
            bits => bits.max(Self::MIN_INDIRECT_BITS),
        }
    }
}

#[cfg(test)]
mod tests;
