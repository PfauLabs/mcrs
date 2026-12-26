use mcrs_minecraft_anvil::ChunkError;
use mcrs_minecraft_region_file::{RegionError, RegionErrorKind};
use mcrs_voxel::RegionPos;

use crate::column_damage::{ColumnDamage, RegionDamage};
use crate::quarantine::CopyFailure;

#[derive(Debug, thiserror::Error)]
pub enum RegionDiskError {
    #[error(transparent)]
    Anvil(#[from] RegionError),
    #[error(transparent)]
    Region(#[from] RegionErrorKind),
    #[error(transparent)]
    Chunk(#[from] ChunkError),
    #[error(transparent)]
    Damage(ColumnDamage),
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
    #[error("a full column lacks one of its four heightmaps")]
    MissingHeightmaps,
    #[error(
        "region {},{} is damaged ({damage}) and the disk has no quarantine directory for a copy",
        region.x,
        region.z
    )]
    NoQuarantine {
        region: RegionPos,
        damage: RegionDamage,
    },
    #[error(
        "region {},{} is damaged ({damage}) and its copy to quarantine failed: {cause}",
        region.x,
        region.z
    )]
    Quarantine {
        region: RegionPos,
        damage: RegionDamage,
        cause: CopyFailure,
    },
    #[error(
        "region {},{} is damaged and waits for a new attempt of its copy to quarantine, the last attempt failed: {cause}",
        region.x,
        region.z
    )]
    CopyPaused {
        region: RegionPos,
        cause: CopyFailure,
    },
}
