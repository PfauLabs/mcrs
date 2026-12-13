use mcrs_minecraft_anvil::ChunkError;
use mcrs_minecraft_region_file::{RegionError, RegionErrorKind};
use mcrs_voxel::{ColumnPos, RegionPos};

#[derive(Debug, thiserror::Error)]
pub enum RegionDiskError {
    #[error(transparent)]
    Anvil(#[from] RegionError),
    #[error(transparent)]
    Region(#[from] RegionErrorKind),
    #[error(transparent)]
    Chunk(#[from] ChunkError),
    #[error("section Y {0} does not fit the save")]
    SectionY(i32),
    #[error("the registries hold no biomes")]
    NoBiomes,
    #[error("block state {0} is not in the block table")]
    UnknownBlock(u16),
    #[error("block tick {0} is not in the block table")]
    UnknownBlockTick(u16),
    #[error("fluid tick {0} is not in the fluid table")]
    UnknownFluidTick(u16),
    #[error("biome {0} is not in the biome registry")]
    UnknownBiome(u8),
    #[error("block entity {0} cannot be written")]
    BlockEntity(#[from] mcrs_minecraft_nbt::Error),
    #[error("the record was encoded for another disk")]
    OtherDisk,
    #[error("region {0:?} is not open")]
    NoRegion(RegionPos),
    #[error("column {0:?} is unreadable and the copy of its region failed")]
    Unreadable(ColumnPos),
    #[error("a full column lacks one of its four heightmaps")]
    MissingHeightmaps,
    #[error("the container of a section cannot be built")]
    Container,
    #[error("region {x},{z} cannot be quarantined: {source}")]
    Quarantine {
        x: i32,
        z: i32,
        source: std::io::Error,
    },
}
