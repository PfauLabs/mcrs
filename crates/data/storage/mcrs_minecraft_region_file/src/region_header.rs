use std::fs::File;
use std::io;

use mcrs_voxel::{ColumnPos, RegionPos};

use crate::record_method::RecordMethod;
use crate::region_error::RegionErrorKind;
use crate::region_layout::{
    CHUNK_HEADER_BYTES, HEADER_BYTES, HEADER_SECTORS, Record, RecordFrame, SECTOR_BYTES, SLOTS,
    Stored, be_i32, put_be, read_header, sectors_of, slot_column, slot_index,
};
use crate::stored_record::record_method;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RegionHeader {
    file_bytes: u64,
    records: Vec<HeaderRecord>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct HeaderRecord {
    pos: ColumnPos,
    record: Record,
    timestamp: i32,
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
        Self::new(pos, region, region.len() as u64)
    }

    pub fn load(pos: RegionPos, file: &File) -> io::Result<Self> {
        let mut header = Vec::with_capacity(HEADER_BYTES);
        let file_bytes = read_header(file, &mut header)?;
        Ok(Self::new(pos, &header, file_bytes))
    }

    fn new(pos: RegionPos, header: &[u8], file_bytes: u64) -> Self {
        let mut records: Vec<_> = (0..SLOTS)
            .filter_map(|slot| {
                let at = slot * 4;
                let entry = be_i32(header, at).filter(|&entry| entry != 0)?;
                Some(HeaderRecord {
                    pos: slot_column(pos, slot),
                    record: Record::from_entry(entry.cast_unsigned()),
                    timestamp: be_i32(header, SECTOR_BYTES + at).unwrap_or(0),
                })
            })
            .collect();
        records.sort_unstable_by_key(|held| held.record.sector);
        Self {
            file_bytes,
            records,
        }
    }

    pub fn check(&self) -> Result<(), RegionErrorKind> {
        if self.file_bytes < HEADER_BYTES as u64 {
            return Err(RegionErrorKind::Io(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "the file is shorter than its header",
            )));
        }
        let sectors = sectors_of(self.file_bytes);
        for held in &self.records {
            held.record.within(sectors, held.pos)?;
        }
        let next = self.records.iter().skip(1);
        match self
            .records
            .iter()
            .zip(next)
            .find(|(held, next)| held.record.end() > next.record.sector)
        {
            Some((held, next)) => Err(RegionErrorKind::Overlap {
                x: next.pos.x,
                z: next.pos.z,
                other_x: held.pos.x,
                other_z: held.pos.z,
            }),
            None => Ok(()),
        }
    }

    pub fn present(&self) -> impl Iterator<Item = ColumnPos> + '_ {
        self.records.iter().map(|held| held.pos)
    }

    pub fn records<'a>(
        &'a self,
        region: &'a [u8],
    ) -> impl Iterator<Item = (ColumnPos, Result<RawRecord<'a>, RegionErrorKind>)> {
        let sectors = sectors_of(self.file_bytes);
        self.records.iter().map(move |held| {
            let record = held
                .record
                .within(sectors, held.pos)
                .and_then(|record| RawRecord::read(region, record, held.pos));
            (held.pos, record)
        })
    }

    pub fn retain(&mut self, mut keep: impl FnMut(ColumnPos) -> bool) {
        self.records.retain(|held| keep(held.pos));
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }

    #[must_use]
    pub fn file_bytes(&self) -> u64 {
        self.file_bytes
    }

    #[must_use]
    pub fn packed_bytes(&self) -> u64 {
        HEADER_BYTES as u64 + sector_bytes(&self.records)
    }

    pub fn pack(&self, region: &mut Vec<u8>) -> Result<(), RegionErrorKind> {
        self.check()?;
        let cut = || RegionErrorKind::Io(io::ErrorKind::UnexpectedEof.into());
        let padded = region.len().checked_next_multiple_of(SECTOR_BYTES);
        region.resize(padded.ok_or_else(cut)?, 0);
        let (sectors, _) = region.as_chunks_mut::<SECTOR_BYTES>();
        let mut header = [0; HEADER_BYTES];
        let mut sector = HEADER_SECTORS;
        for held in &self.records {
            let at = slot_index(held.pos) * 4;
            let count = held.record.count;
            put_be(&mut header, at, Record { sector, count }.entry());
            put_be(
                &mut header,
                SECTOR_BYTES + at,
                held.timestamp.cast_unsigned(),
            );
            for (to, from) in (sector..).zip(held.record.sector..held.record.end()) {
                let moved = *sectors.get(from as usize).ok_or_else(cut)?;
                *sectors.get_mut(to as usize).ok_or_else(cut)? = moved;
            }
            sector += count;
        }
        *region.first_chunk_mut().ok_or_else(cut)? = header;
        region.truncate(sector as usize * SECTOR_BYTES);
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

fn sector_bytes(records: &[HeaderRecord]) -> u64 {
    records
        .iter()
        .map(|held| u64::from(held.record.count) * SECTOR_BYTES as u64)
        .sum()
}
