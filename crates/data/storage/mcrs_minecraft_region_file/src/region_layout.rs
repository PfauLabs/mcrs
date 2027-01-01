use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;

use mcrs_minecraft_numeric::SortKey;
use mcrs_voxel::{ColumnPos, RegionPos};

use crate::region_error::RegionErrorKind;

pub const SECTOR_BYTES: usize = 4096;

#[must_use]
pub fn external_file_name(pos: ColumnPos) -> String {
    format!("c.{}.{}.mcc", pos.x, pos.z)
}

#[must_use]
pub fn external_file_pos(path: &Path) -> Option<ColumnPos> {
    let [x, z] = parse_file_name(path, "c", "mcc")?;
    Some(ColumnPos::new(x, z))
}

#[must_use]
pub fn region_file_name(pos: RegionPos) -> String {
    format!("r.{}.{}.mca", pos.x, pos.z)
}

#[must_use]
pub fn region_file_pos(path: &Path) -> Option<RegionPos> {
    let [x, z] = parse_file_name(path, "r", "mca")?;
    Some(RegionPos::new(x, z))
}

fn parse_file_name(path: &Path, prefix: &str, extension: &str) -> Option<[i32; 2]> {
    let mut parts = path.file_name()?.to_str()?.split('.');
    let (first, x, z, last) = (parts.next()?, parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some() || first != prefix || last != extension {
        return None;
    }
    Some([x.parse().ok()?, z.parse().ok()?])
}

pub(crate) const SLOTS: usize = 1024;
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

    pub(crate) fn end(self) -> u32 {
        self.sector + self.count
    }

    pub(crate) fn within(
        self,
        file_sectors: u64,
        ColumnPos { x, z }: ColumnPos,
    ) -> Result<Self, RegionErrorKind> {
        let Self { sector, count } = self;
        if sector < HEADER_SECTORS {
            return Err(RegionErrorKind::SectorInHeader { x, z, sector });
        }
        if count == 0 {
            return Err(RegionErrorKind::NoSectors { x, z, sector });
        }
        let end = self.end();
        let sectors = usize::try_from(file_sectors).unwrap_or(usize::MAX);
        if end as usize > sectors {
            return Err(RegionErrorKind::SectorOutOfBounds {
                x,
                z,
                sector,
                end,
                sectors,
            });
        }
        Ok(self)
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RecordFrame {
    pub(crate) version: u8,
    pub(crate) end: usize,
}

impl RecordFrame {
    pub(crate) fn read(
        span: &[u8],
        ColumnPos { x, z }: ColumnPos,
    ) -> Result<Self, RegionErrorKind> {
        let available = span.len().saturating_sub(CHUNK_HEADER_BYTES);
        let (Some(length), Some(&version)) = (be_i32(span, 0), span.get(4)) else {
            return Err(RegionErrorKind::PayloadLength {
                x,
                z,
                length: 0,
                available,
            });
        };
        usize::try_from(length)
            .ok()
            .and_then(|length| length.checked_sub(1))
            .and_then(|stored| stored.checked_add(CHUNK_HEADER_BYTES))
            .filter(|&end| end <= span.len())
            .map(|end| Self { version, end })
            .ok_or(RegionErrorKind::PayloadLength {
                x,
                z,
                length,
                available,
            })
    }
}

pub(crate) fn sectors_of(bytes: u64) -> u64 {
    let sector_bytes = SECTOR_BYTES as u64;
    bytes / sector_bytes + u64::from(!bytes.is_multiple_of(sector_bytes))
}

pub(crate) fn be_i32(bytes: &[u8], at: usize) -> Option<i32> {
    bytes
        .get(at..)?
        .first_chunk()
        .copied()
        .map(i32::from_be_bytes)
}

pub(crate) fn put_be(bytes: &mut [u8], at: usize, value: u32) {
    if let Some(slot) = bytes.get_mut(at..).and_then(<[u8]>::first_chunk_mut) {
        *slot = value.to_be_bytes();
    }
}

pub(crate) fn slot_index(pos: ColumnPos) -> usize {
    (RegionPos::local_z(pos) * RegionPos::SIZE as i32 + RegionPos::local_x(pos)) as usize
}
