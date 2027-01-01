use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};

use mcrs_voxel::{ColumnPos, RegionPos};

use crate::record_method::RecordMethod;
use crate::region_error::RegionErrorKind;
use crate::region_layout::{
    CHUNK_HEADER_BYTES, EXTERNAL_STREAM_FLAG, HEADER_BYTES, HEADER_SECTORS, Record, RecordFrame,
    SECTOR_BYTES, SLOTS, be_i32, put_be, sectors_of, slot_index,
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
        let file_bytes = file.metadata()?.len();
        let mut header = Vec::with_capacity(HEADER_BYTES);
        file.take(HEADER_BYTES as u64).read_to_end(&mut header)?;
        Ok(Self::new(pos, &header, file_bytes))
    }

    fn new(pos: RegionPos, header: &[u8], file_bytes: u64) -> Self {
        let mut records: Vec<_> = (0..SLOTS)
            .filter_map(|slot| {
                let at = slot * 4;
                let entry = be_i32(header, at).filter(|&entry| entry != 0)?;
                Some(HeaderRecord {
                    pos: pos.column_at(
                        (slot % RegionPos::SIZE) as i32,
                        (slot / RegionPos::SIZE) as i32,
                    ),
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

    pub fn pack(&self, mut file: &File, out: &mut Vec<u8>) -> io::Result<()> {
        out.clear();
        out.reserve(usize::try_from(self.packed_bytes()).unwrap_or(0));
        out.resize(HEADER_BYTES, 0);
        let mut sector = HEADER_SECTORS;
        for held in &self.records {
            let at = slot_index(held.pos) * 4;
            let count = held.record.count;
            put_be(out, at, (sector << 8) | count);
            put_be(out, SECTOR_BYTES + at, held.timestamp.cast_unsigned());
            sector += count;
        }
        for run in self
            .records
            .chunk_by(|held, next| held.record.end() == next.record.sector)
        {
            let start = run.first().map_or(0, |held| held.record.sector);
            let wanted = sector_bytes(run);
            file.seek(SeekFrom::Start(u64::from(start) * SECTOR_BYTES as u64))?;
            let missing = wanted.saturating_sub(file.take(wanted).read_to_end(out)? as u64);
            if missing >= SECTOR_BYTES as u64 {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
            out.resize(out.len() + missing as usize, 0);
        }
        Ok(())
    }
}

impl<'a> RawRecord<'a> {
    fn read(region: &'a [u8], record: Record, pos: ColumnPos) -> Result<Self, RegionErrorKind> {
        let start = record.sector as usize * SECTOR_BYTES;
        let end = (record.end() as usize * SECTOR_BYTES).min(region.len());
        let span = region.get(start..end).unwrap_or_default();
        let RecordFrame { version, end } = RecordFrame::read(span, pos)?;
        Ok(Self {
            method: record_method(version & !EXTERNAL_STREAM_FLAG, pos.x, pos.z)?,
            payload: if version & EXTERNAL_STREAM_FLAG == 0 {
                RawPayload::InRegion(span.get(CHUNK_HEADER_BYTES..end).unwrap_or_default())
            } else {
                RawPayload::External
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
