use std::fs::File;
use std::io::{Read, Seek, SeekFrom};

use mcrs_minecraft_numeric::SortKey;
use mcrs_voxel::ColumnPos;

pub const SECTOR_BYTES: usize = 4096;

pub(crate) const HEADER_SECTORS: u32 = 2;
pub(crate) const HEADER_BYTES: usize = HEADER_SECTORS as usize * SECTOR_BYTES;
pub(crate) const CHUNK_HEADER_BYTES: usize = 5;
pub(crate) const EXTERNAL_STREAM_FLAG: u8 = 128;
pub(crate) const MAX_RECORD_SECTORS: usize = 255;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Record {
    pub(crate) sector: u32,
    pub(crate) count: u32,
}

pub(crate) struct BySector;

impl SortKey<'_, Record> for BySector {
    type Key = u32;

    fn key(record: &Record) -> u32 {
        record.sector
    }
}

impl Record {
    pub(crate) fn read_version(self, mut file: &File) -> Option<u8> {
        let offset = u64::from(self.sector) * SECTOR_BYTES as u64 + 4;
        file.seek(SeekFrom::Start(offset)).ok()?;
        let mut version = [0];
        file.read_exact(&mut version).ok()?;
        Some(version[0])
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct PlacedRecord {
    pub(crate) slot: usize,
    pub(crate) pos: ColumnPos,
    pub(crate) record: Record,
    pub(crate) stored: Stored,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Stored {
    InRegion,
    External,
}
