use std::convert::Infallible;
use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
#[error("{path}: {kind}")]
pub struct RegionError<E = Infallible> {
    pub path: PathBuf,
    pub kind: RegionErrorKind<E>,
}

#[derive(Debug, thiserror::Error)]
pub enum RegionErrorKind<E = Infallible> {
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
    #[error("chunk {x},{z}: its sectors overlap the sectors of chunk {other_x},{other_z}")]
    Overlap {
        x: i32,
        z: i32,
        other_x: i32,
        other_z: i32,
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
    Parse(E),
}

impl RegionError {
    #[must_use]
    pub fn is_not_found(&self) -> bool {
        matches!(&self.kind, RegionErrorKind::Io(source) if source.kind() == std::io::ErrorKind::NotFound)
    }
}

impl RegionErrorKind {
    #[must_use]
    pub fn widen<E>(self) -> RegionErrorKind<E> {
        match self {
            Self::Io(source) => RegionErrorKind::Io(source),
            Self::FileName => RegionErrorKind::FileName,
            Self::WrongRegion {
                x,
                z,
                chunk_region_x,
                chunk_region_z,
                region_x,
                region_z,
            } => RegionErrorKind::WrongRegion {
                x,
                z,
                chunk_region_x,
                chunk_region_z,
                region_x,
                region_z,
            },
            Self::SectorInHeader { x, z, sector } => {
                RegionErrorKind::SectorInHeader { x, z, sector }
            }
            Self::NoSectors { x, z, sector } => RegionErrorKind::NoSectors { x, z, sector },
            Self::SectorOutOfBounds {
                x,
                z,
                sector,
                end,
                sectors,
            } => RegionErrorKind::SectorOutOfBounds {
                x,
                z,
                sector,
                end,
                sectors,
            },
            Self::Overlap {
                x,
                z,
                other_x,
                other_z,
            } => RegionErrorKind::Overlap {
                x,
                z,
                other_x,
                other_z,
            },
            Self::PayloadLength {
                x,
                z,
                length,
                available,
            } => RegionErrorKind::PayloadLength {
                x,
                z,
                length,
                available,
            },
            Self::UnknownCompression { x, z, id } => {
                RegionErrorKind::UnknownCompression { x, z, id }
            }
            Self::CustomCompression { x, z } => RegionErrorKind::CustomCompression { x, z },
            Self::Decompress { x, z, source } => RegionErrorKind::Decompress { x, z, source },
            Self::MissingExternal { x, z, name } => RegionErrorKind::MissingExternal { x, z, name },
            Self::Parse(never) => match never {},
        }
    }
}
