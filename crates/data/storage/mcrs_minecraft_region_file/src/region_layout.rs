use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};

use mcrs_minecraft_numeric::SortKey;
use mcrs_voxel::ColumnPos;

pub const SECTOR_BYTES: usize = 4096;

#[must_use]
pub fn external_file_name(pos: ColumnPos) -> String {
    format!("c.{}.{}.mcc", pos.x, pos.z)
}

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

impl Record {
    pub(crate) fn from_entry(entry: u32) -> Self {
        Self {
            sector: entry >> 8,
            count: entry & 0xff,
        }
    }

    pub(crate) fn is_damaged(self, file_sectors: u64) -> bool {
        self.sector < HEADER_SECTORS || self.count == 0 || u64::from(self.sector) >= file_sectors
    }
}

pub(crate) struct BySector;

impl SortKey<'_, Record> for BySector {
    type Key = u32;

    fn key(record: &Record) -> u32 {
        record.sector
    }
}

impl Record {
    pub(crate) fn read_version(self, mut file: &File) -> io::Result<Option<u8>> {
        let offset = u64::from(self.sector) * SECTOR_BYTES as u64 + 4;
        file.seek(SeekFrom::Start(offset))?;
        let mut version = [0];
        match file.read_exact(&mut version) {
            Ok(()) => Ok(Some(version[0])),
            Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => Ok(None),
            Err(error) => Err(error),
        }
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
