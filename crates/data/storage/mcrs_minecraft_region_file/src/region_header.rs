use std::fs::File;
use std::io::{self, Read};

use mcrs_minecraft_numeric::SortedVec;
use mcrs_voxel::{ColumnPos, RegionPos};

use crate::record_method::RecordMethod;
use crate::region_error::RegionErrorKind;
use crate::region_layout::{
    BySector, CHUNK_HEADER_BYTES, HEADER_BYTES, HEADER_SECTORS, Record, RecordFrame, SECTOR_BYTES,
    SLOTS, Stored, be_i32, put_be, sectors_of, slot_column, slot_index,
};
use crate::stored_record::record_method;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RegionHeader {
    pos: RegionPos,
    bytes: Vec<u8>,
    file_bytes: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RawRecord<'a> {
    pub method: RecordMethod,
    pub payload: RawPayload<'a>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RawPayload<'a> {
    InRegion(&'a [u8]),
    External,
}

impl RegionHeader {
    #[must_use]
    pub fn of_region(pos: RegionPos, region: &[u8]) -> Self {
        let header = region.get(..HEADER_BYTES).unwrap_or(region);
        Self::padded(pos, header.to_vec(), region.len() as u64)
    }

    pub fn load(pos: RegionPos, file: &File) -> io::Result<Self> {
        let file_bytes = file.metadata()?.len();
        let mut bytes = Vec::with_capacity(HEADER_BYTES);
        file.take(HEADER_BYTES as u64).read_to_end(&mut bytes)?;
        Ok(Self::padded(pos, bytes, file_bytes))
    }

    pub(crate) fn empty(pos: RegionPos) -> Self {
        Self::padded(pos, Vec::new(), HEADER_BYTES as u64)
    }

    pub(crate) fn unfilled(pos: RegionPos) -> Self {
        Self {
            pos,
            bytes: Vec::new(),
            file_bytes: 0,
        }
    }

    pub(crate) fn copy_from(&mut self, source: &Self) {
        self.pos = source.pos;
        self.file_bytes = source.file_bytes;
        self.bytes.clone_from(&source.bytes);
    }

    fn padded(pos: RegionPos, mut bytes: Vec<u8>, file_bytes: u64) -> Self {
        bytes.resize(HEADER_BYTES, 0);
        Self {
            pos,
            bytes,
            file_bytes,
        }
    }

    #[must_use]
    pub fn pos(&self) -> RegionPos {
        self.pos
    }

    #[must_use]
    pub fn file_bytes(&self) -> u64 {
        self.file_bytes
    }

    pub(crate) fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    pub(crate) fn sectors(&self) -> u64 {
        sectors_of(self.file_bytes)
    }

    pub fn present(&self) -> impl Iterator<Item = ColumnPos> + '_ {
        self.entries().map(|(pos, _)| pos)
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries().next().is_none()
    }

    pub(crate) fn entries(&self) -> impl Iterator<Item = (ColumnPos, Record)> + '_ {
        (0..SLOTS).filter_map(|slot| {
            let pos = slot_column(self.pos, slot);
            self.entry(pos).map(|record| (pos, record))
        })
    }

    pub(crate) fn entry(&self, pos: ColumnPos) -> Option<Record> {
        be_i32(&self.bytes, slot_index(pos) * 4)
            .filter(|&entry| entry != 0)
            .map(|entry| Record::from_entry(entry.cast_unsigned()))
    }

    fn timestamp(&self, pos: ColumnPos) -> u32 {
        be_i32(&self.bytes, SECTOR_BYTES + slot_index(pos) * 4).map_or(0, i32::cast_unsigned)
    }

    pub(crate) fn set(&mut self, pos: ColumnPos, record: Record, timestamp: u32) {
        let at = slot_index(pos) * 4;
        put_be(&mut self.bytes, at, record.entry());
        put_be(&mut self.bytes, SECTOR_BYTES + at, timestamp);
    }

    pub(crate) fn clear(&mut self, pos: ColumnPos) {
        put_be(&mut self.bytes, slot_index(pos) * 4, 0);
    }

    pub(crate) fn grow_to(&mut self, file_bytes: u64) {
        self.file_bytes = self.file_bytes.max(file_bytes);
    }

    pub(crate) fn with_file_bytes(&self, file_bytes: u64) -> Self {
        Self {
            file_bytes,
            ..self.clone()
        }
    }

    pub(crate) fn check_pos(&self, pos: ColumnPos) -> Result<(), RegionErrorKind> {
        let region = RegionPos::from(pos);
        if region == self.pos {
            return Ok(());
        }
        Err(RegionErrorKind::WrongRegion {
            x: pos.x,
            z: pos.z,
            chunk_region_x: region.x,
            chunk_region_z: region.z,
            region_x: self.pos.x,
            region_z: self.pos.z,
        })
    }

    pub(crate) fn record(&self, pos: ColumnPos) -> Result<Option<Record>, RegionErrorKind> {
        self.check_pos(pos)?;
        self.entry(pos)
            .map(|record| record.within(self.sectors(), pos))
            .transpose()
    }

    pub fn damaged_slots(&self) -> impl Iterator<Item = (ColumnPos, RegionErrorKind)> + '_ {
        let sectors = self.sectors();
        self.entries()
            .filter(move |(_, record)| record.is_damaged(sectors))
            .filter_map(move |(pos, record)| Some((pos, record.within(sectors, pos).err()?)))
    }

    pub fn check(&self) -> Result<(), RegionErrorKind> {
        self.checked_by_sector().map(|_| ())
    }

    fn checked_by_sector(
        &self,
    ) -> Result<SortedVec<(ColumnPos, Record), BySector>, RegionErrorKind> {
        if self.file_bytes < HEADER_BYTES as u64 {
            return Err(RegionErrorKind::Io(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "the file is shorter than its header",
            )));
        }
        let records: SortedVec<_, BySector> = self.entries().collect();
        for &(pos, record) in &records {
            record.within(self.sectors(), pos)?;
        }
        let next = records.iter().skip(1);
        match records
            .iter()
            .zip(next)
            .find(|((_, record), (_, next))| record.end() > next.sector)
        {
            Some((&(other, _), &(pos, _))) => Err(RegionErrorKind::Overlap {
                x: pos.x,
                z: pos.z,
                other_x: other.x,
                other_z: other.z,
            }),
            None => Ok(records),
        }
    }

    pub fn records<'a>(
        &'a self,
        region: &'a [u8],
    ) -> impl Iterator<Item = (ColumnPos, Result<RawRecord<'a>, RegionErrorKind>)> {
        let sectors = self.sectors();
        self.entries().map(move |(pos, record)| {
            let record = record
                .within(sectors, pos)
                .and_then(|record| RawRecord::read(region, record, pos));
            (pos, record)
        })
    }

    pub fn retain(&mut self, mut keep: impl FnMut(ColumnPos) -> bool) {
        for slot in 0..SLOTS {
            let pos = slot_column(self.pos, slot);
            if self.entry(pos).is_some() && !keep(pos) {
                self.clear(pos);
            }
        }
    }

    #[must_use]
    pub fn packed_bytes(&self) -> u64 {
        let sectors: u64 = self
            .entries()
            .map(|(_, record)| u64::from(record.count))
            .sum();
        HEADER_BYTES as u64 + sectors * SECTOR_BYTES as u64
    }

    pub fn pack(&self, region: &[u8], out: &mut Vec<u8>) -> Result<(), RegionErrorKind> {
        let records = self.checked_by_sector()?;
        let mut packed = Self::empty(self.pos);
        let mut sector = HEADER_SECTORS;
        for &(pos, record) in &records {
            packed.set(pos, Record { sector, ..record }, self.timestamp(pos));
            sector += record.count;
        }
        out.clear();
        out.extend_from_slice(&packed.bytes);
        for (_, record) in &records {
            let held = record.bytes();
            let end = held.end.min(self.file_bytes);
            let bytes = region
                .get(held.start as usize..end as usize)
                .ok_or_else(|| RegionErrorKind::Io(io::ErrorKind::UnexpectedEof.into()))?;
            out.extend_from_slice(bytes);
            out.resize(out.len() + (held.end - end) as usize, 0);
        }
        Ok(())
    }
}

impl<'a> RawRecord<'a> {
    fn read(region: &'a [u8], record: Record, pos: ColumnPos) -> Result<Self, RegionErrorKind> {
        let bytes = record.bytes();
        let end = (bytes.end as usize).min(region.len());
        let span = region.get(bytes.start as usize..end).unwrap_or_default();
        let RecordFrame {
            method,
            stored,
            end,
        } = RecordFrame::read(span, pos)?;
        Ok(Self {
            method: record_method(method, pos.x, pos.z)?,
            payload: match stored {
                Stored::InRegion => {
                    RawPayload::InRegion(span.get(CHUNK_HEADER_BYTES..end).unwrap_or_default())
                }
                Stored::External => RawPayload::External,
            },
        })
    }
}
