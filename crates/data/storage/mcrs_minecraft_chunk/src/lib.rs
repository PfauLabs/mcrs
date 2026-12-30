pub mod column_heights;
pub mod container;
pub mod light;
pub mod light_storage;
pub mod nibbles;
mod packed_array;
pub mod section;
pub mod voxel_palette;
mod wire_container;
mod wire_size;

pub use column_heights::ColumnHeights;
pub use container::{AbstractCube, HeterogeneousPaletteData, PaletteEntry, PalettedContainer};
pub use light::{BlockLight, LightLayer, SkyLight};
pub use light_storage::LightStorage;
pub use nibbles::SectionNibbles;
pub use packed_array::{Bits, DataLength, PackedArray, RemapError};
pub use section::SectionKind;
pub use voxel_palette::{ChunkBlocks, SharedVoxelPalette, VoxelId, VoxelPalette, section_states};
pub use wire_container::{
    ContainerError, DirectWidth, MapError, PaletteForm, SectionEntry, SectionValue, WireContainer,
    WireLayout, WordCount, decode_container, direct_bits, encode_cells, encode_container,
};

pub use wire_size::{
    BIT_SET_WORD_BYTES, BLOCK_ENTITY_HEADER_BYTES, BLOCK_EVENT_HEAD, LIGHT_BIT_SETS,
    NON_AIR_COUNT_BYTES, POSITION_BYTES, SECTION_COUNTS_BYTES,
};

#[cfg(test)]
mod tests;
