use std::path::PathBuf;

use crate::chunk_error::ChunkError;

#[derive(Debug, thiserror::Error)]
#[error("{path}: {kind}")]
pub struct RegionError {
    pub path: PathBuf,
    pub kind: RegionErrorKind,
}

#[derive(Debug, thiserror::Error)]
pub enum RegionErrorKind {
    #[error("{0}")]
    Io(#[from] std::io::Error),
    #[error("file name is not `r.<x>.<z>.mca`")]
    FileName,
    #[error(
        "chunk {x},{z} belongs to region {chunk_region_x},{chunk_region_z}, not {region_x},{region_z}"
    )]
    WrongRegion {
        x: i32,
        z: i32,
        chunk_region_x: i32,
        chunk_region_z: i32,
        region_x: i32,
        region_z: i32,
    },
    #[error("chunk {x},{z}: sector {sector} overlaps the header")]
    SectorInHeader { x: i32, z: i32, sector: u32 },
    #[error("chunk {x},{z}: the header entry at sector {sector} has a sector count of 0")]
    NoSectors { x: i32, z: i32, sector: u32 },
    #[error("chunk {x},{z}: sectors {sector}..{end} run past the {sectors}-sector file")]
    SectorOutOfBounds {
        x: i32,
        z: i32,
        sector: u32,
        end: u32,
        sectors: usize,
    },
    #[error(
        "chunk {x},{z}: payload length {length}, but only {available} bytes are in its sectors"
    )]
    PayloadLength {
        x: i32,
        z: i32,
        length: i32,
        available: usize,
    },
    #[error("chunk {x},{z}: compression id {id} is not a RegionFileVersion")]
    UnknownCompression { x: i32, z: i32, id: u8 },
    #[error("chunk {x},{z}: compression id 127 is the custom scheme, which has no reader")]
    CustomCompression { x: i32, z: i32 },
    #[error("chunk {x},{z}: {source}")]
    Decompress {
        x: i32,
        z: i32,
        source: std::io::Error,
    },
    #[error("chunk {x},{z}: external chunk file `{name}` is missing")]
    MissingExternal { x: i32, z: i32, name: String },
    #[error("{0}")]
    Chunk(#[from] ChunkError),
}
