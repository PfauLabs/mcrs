use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::mem;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use flate2::read::{GzDecoder, ZlibDecoder};
use lz4_java_wrc::Lz4BlockInput;
use mcrs_atomic_file::{force_directory, temp_path};

use crate::directory_entry::DirectoryEntry;
use crate::record_method::MethodRecovery;
use crate::record_method::RecordMethod;
use crate::record_payload::RecordPayload;
use crate::record_read::RecordRead;
use crate::record_write::{RegionRecord, SynchronousWrites, WrittenBatch};
use crate::region_error::{RegionError, RegionErrorKind};
use crate::region_layout::BySector;
use crate::region_layout::PlacedRecord;
use crate::region_layout::Record;
use crate::region_layout::Stored;
use crate::region_layout::{
    CHUNK_HEADER_BYTES, EXTERNAL_STREAM_FLAG, HEADER_BYTES, HEADER_SECTORS, SECTOR_BYTES,
};
use crate::unforced::Unforced;
use mcrs_minecraft_numeric::{OnEqual, SortedVec};
use mcrs_voxel::ColumnPos;
use mcrs_voxel::RegionPos;

pub const REGION_SIDE: i32 = 32;

const MAX_FIRST_SECTOR: u32 = (1 << 24) - 1;
const SLOTS: usize = 1024;
const PADDING: [u8; SECTOR_BYTES] = [0; SECTOR_BYTES];

impl std::fmt::Debug for RegionFile {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RegionFile")
            .field("path", &self.path)
            .field("pos", &self.pos)
            .field("bytes", &self.bytes.len())
            .finish()
    }
}

pub struct RegionFile {
    path: PathBuf,
    pos: RegionPos,
    bytes: Vec<u8>,
    len: u64,
    handle: Handle,
    used: SortedVec<Record, BySector>,
    damaged: Vec<usize>,
    placed: Vec<PlacedRecord>,
    failed: Vec<PlacedRecord>,
    next_header: Vec<u8>,
    directory_entry: DirectoryEntry,
}

enum Handle {
    New,
    Read(File),
    ReadWrite(File),
}

impl Handle {
    fn file(&self) -> Option<&File> {
        match self {
            Self::New => None,
            Self::Read(file) | Self::ReadWrite(file) => Some(file),
        }
    }
}

impl RegionFile {
    pub fn open(path: impl AsRef<Path>) -> Result<Self, RegionError> {
        let path = path.as_ref();
        let at = |kind: RegionErrorKind| RegionError {
            path: path.to_path_buf(),
            kind,
        };
        let pos = parse_region_name(path).ok_or_else(|| at(RegionErrorKind::FileName))?;
        let mut file =
            File::open(path).map_err(|source| at(RegionErrorKind::Io(absence_or(source, path))))?;
        let len = file
            .metadata()
            .map_err(|source| at(RegionErrorKind::Io(source)))?
            .len();
        let mut bytes = Vec::with_capacity(HEADER_BYTES);
        Read::by_ref(&mut file)
            .take(HEADER_BYTES as u64)
            .read_to_end(&mut bytes)
            .map_err(|source| at(RegionErrorKind::Io(source)))?;
        bytes.resize(HEADER_BYTES, 0);
        Ok(Self {
            path: path.to_path_buf(),
            pos,
            bytes,
            len,
            handle: Handle::Read(file),
            used: SortedVec::new(),
            damaged: Vec::new(),
            placed: Vec::new(),
            failed: Vec::new(),
            next_header: Vec::new(),
            directory_entry: DirectoryEntry::Forced,
        })
    }

    pub fn create(pos: RegionPos, path: impl AsRef<Path>) -> Self {
        Self {
            path: path.as_ref().to_path_buf(),
            pos,
            bytes: vec![0; HEADER_BYTES],
            len: HEADER_BYTES as u64,
            handle: Handle::New,
            used: SortedVec::new(),
            damaged: Vec::new(),
            placed: Vec::new(),
            failed: Vec::new(),
            next_header: Vec::new(),
            directory_entry: DirectoryEntry::Unforced,
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    #[must_use]
    pub fn exists(&self) -> bool {
        !is_absent(&self.path)
    }

    pub fn pos(&self) -> RegionPos {
        self.pos
    }

    #[cfg(test)]
    pub fn bytes_held(&self) -> usize {
        self.bytes.len()
    }

    pub fn damaged_slots(&self) -> impl Iterator<Item = (ColumnPos, RegionErrorKind)> + '_ {
        self.present()
            .filter_map(|pos| self.record(pos).err().map(|damage| (pos, damage)))
    }

    pub fn external_columns(&self) -> io::Result<Vec<ColumnPos>> {
        let mut externals = Vec::new();
        let Some(file) = self.handle.file() else {
            return Ok(externals);
        };
        for pos in self.present() {
            let Ok(Some(record)) = self.record(pos) else {
                continue;
            };
            let version = record.read_version(file)?;
            if version.is_some_and(|version| version & EXTERNAL_STREAM_FLAG != 0) {
                externals.push(pos);
            }
        }
        Ok(externals)
    }

    pub fn present(&self) -> impl Iterator<Item = ColumnPos> + '_ {
        (0..REGION_SIDE * REGION_SIDE)
            .filter(move |&slot| self.header_entry(slot as usize) != 0)
            .map(move |slot| self.pos.column_at(slot % REGION_SIDE, slot / REGION_SIDE))
    }

    pub fn read_record<T, E>(
        &self,
        pos: ColumnPos,
        parse: impl Fn(&[u8]) -> Result<Option<T>, E>,
    ) -> Result<Option<RecordRead<T>>, RegionError<E>> {
        self.decode_record(pos, parse).map_err(|kind| RegionError {
            path: self.path.clone(),
            kind,
        })
    }

    fn decode_record<T, E>(
        &self,
        pos: ColumnPos,
        parse: impl Fn(&[u8]) -> Result<Option<T>, E>,
    ) -> Result<Option<RecordRead<T>>, RegionErrorKind<E>> {
        let ColumnPos { x, z } = pos;
        let Some(stored) = self.stored_payload(pos).map_err(RegionErrorKind::widen)? else {
            return Ok(None);
        };
        let payload = stored.payload();
        let decode = |method: RecordMethod| {
            decompress(method, payload, x, z)
                .map_err(RegionErrorKind::widen)
                .and_then(|bytes| parse(&bytes).map_err(RegionErrorKind::Parse))
        };
        let stub = record_method(stored.method, x, z).map_err(RegionErrorKind::widen)?;
        let error = match decode(stub) {
            Ok(value) => return Ok(value.map(|value| RecordRead::new(value, None))),
            Err(error) => error,
        };
        if stored.location == RecordLocation::Inline {
            return Err(error);
        }
        let Some(selected) = select_method(payload).filter(|&method| method != stub) else {
            return Err(error);
        };
        let recovery = MethodRecovery { stub, selected };
        decode(selected)
            .map(|value| value.map(|value| RecordRead::new(value, Some(recovery))))
            .map_err(|_| error)
    }

    fn header_entry(&self, slot: usize) -> i32 {
        be_i32(&self.bytes, slot * 4).unwrap_or(0)
    }

    pub(crate) fn record(&self, pos: ColumnPos) -> Result<Option<Record>, RegionErrorKind> {
        let ColumnPos { x, z } = pos;
        let chunk_region = RegionPos::from(pos);
        if chunk_region != self.pos {
            return Err(RegionErrorKind::WrongRegion {
                x,
                z,
                chunk_region_x: chunk_region.x,
                chunk_region_z: chunk_region.z,
                region_x: self.pos.x,
                region_z: self.pos.z,
            });
        }

        let entry = self.header_entry(slot_index(pos));
        if entry == 0 {
            return Ok(None);
        }
        let sector = (entry as u32) >> 8;
        let count = (entry as u32) & 0xff;
        if sector < HEADER_SECTORS {
            return Err(RegionErrorKind::SectorInHeader { x, z, sector });
        }
        if count == 0 {
            return Err(RegionErrorKind::NoSectors { x, z, sector });
        }
        let end = sector + count;
        let sector_bytes = SECTOR_BYTES as u64;
        let file_sectors =
            self.len / sector_bytes + u64::from(!self.len.is_multiple_of(sector_bytes));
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
        Ok(Some(Record { sector, count }))
    }

    fn record_span(&self, record: Record) -> Result<Vec<u8>, RegionErrorKind> {
        let file = self.handle.file().ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "the region file is not written yet",
            )
        })?;
        Ok(read_sectors(file, record)?)
    }

    pub fn read_nbt(&self, pos: ColumnPos) -> Result<Option<Vec<u8>>, RegionErrorKind> {
        let ColumnPos { x, z } = pos;
        let Some(stored) = self.stored_payload(pos)? else {
            return Ok(None);
        };
        decompress(record_method(stored.method, x, z)?, stored.payload(), x, z).map(Some)
    }

    fn stored_payload(&self, pos: ColumnPos) -> Result<Option<StoredPayload>, RegionErrorKind> {
        let ColumnPos { x, z } = pos;
        let Some(record) = self.record(pos)? else {
            return Ok(None);
        };
        let span = self.record_span(record)?;
        let available = span.len().saturating_sub(CHUNK_HEADER_BYTES);
        let (Some(length), Some(&version)) = (be_i32(&span, 0), span.get(4)) else {
            return Err(RegionErrorKind::PayloadLength {
                x,
                z,
                length: 0,
                available,
            });
        };
        let end = usize::try_from(length)
            .ok()
            .and_then(|length| length.checked_sub(1))
            .and_then(|stored| stored.checked_add(CHUNK_HEADER_BYTES))
            .filter(|&end| end <= span.len());
        let Some(end) = end else {
            return Err(RegionErrorKind::PayloadLength {
                x,
                z,
                length,
                available,
            });
        };

        if version & EXTERNAL_STREAM_FLAG != 0 {
            let name = format!("c.{x}.{z}.mcc");
            let external = self.path.with_file_name(&name);
            let bytes = fs::read(&external).map_err(|source| {
                let source = absence_or(source, &external);
                match source.kind() {
                    io::ErrorKind::NotFound => RegionErrorKind::MissingExternal { x, z, name },
                    _ => RegionErrorKind::Io(source),
                }
            })?;
            return Ok(Some(StoredPayload {
                method: version & !EXTERNAL_STREAM_FLAG,
                location: RecordLocation::External,
                start: 0,
                end: bytes.len(),
                bytes,
            }));
        }

        Ok(Some(StoredPayload {
            method: version,
            location: RecordLocation::Inline,
            start: CHUNK_HEADER_BYTES,
            end,
            bytes: span,
        }))
    }

    pub fn write_record(
        &mut self,
        pos: ColumnPos,
        payload: &RecordPayload,
        sync: SynchronousWrites,
    ) -> Result<WrittenBatch, RegionError> {
        self.write_batch([RegionRecord { pos, payload }], sync)
    }

    pub fn write_batch<'a>(
        &mut self,
        records: impl IntoIterator<Item = RegionRecord<'a>, IntoIter: Clone>,
        sync: SynchronousWrites,
    ) -> Result<WrittenBatch, RegionError> {
        self.write_batch_data(records, sync)?;
        self.commit_batch(sync)
    }

    #[must_use]
    pub fn has_failed_records(&self) -> bool {
        !self.failed.is_empty()
    }

    fn write_batch_data<'a>(
        &mut self,
        records: impl IntoIterator<Item = RegionRecord<'a>, IntoIter: Clone>,
        sync: SynchronousWrites,
    ) -> Result<(), RegionError> {
        let records = records.into_iter();
        if let Err(error) = self.place_batch(records.clone()) {
            self.placed.clear();
            return Err(error);
        }
        let written = self.write_placed(records, sync);
        if written.is_err() {
            self.keep_failed();
        }
        written
    }

    fn commit_batch(&mut self, sync: SynchronousWrites) -> Result<WrittenBatch, RegionError> {
        let committed = self.commit_placed(sync);
        if committed.is_err() {
            self.keep_failed();
        }
        committed
    }

    fn keep_failed(&mut self) {
        self.failed.append(&mut self.placed);
    }

    fn place_batch<'a>(
        &mut self,
        records: impl Iterator<Item = RegionRecord<'a>>,
    ) -> Result<(), RegionError> {
        self.placed.clear();
        self.collect_used();
        for RegionRecord { pos, payload } in records {
            let region = RegionPos::from(pos);
            if region != self.pos {
                return Err(self.error(RegionErrorKind::WrongRegion {
                    x: pos.x,
                    z: pos.z,
                    chunk_region_x: region.x,
                    chunk_region_z: region.z,
                    region_x: self.pos.x,
                    region_z: self.pos.z,
                }));
            }
            let (stored, count) = if payload.is_external() {
                (Stored::External, 1)
            } else {
                (Stored::InRegion, payload.sectors())
            };
            let record = u32::try_from(count)
                .ok()
                .and_then(|count| {
                    let sector = first_fit(&self.used, count)?;
                    Some(Record { sector, count })
                })
                .ok_or_else(|| self.error(RegionErrorKind::Io(region_full())))?;
            self.used.insert(record, OnEqual::After);
            self.placed.push(PlacedRecord {
                slot: slot_index(pos),
                pos,
                record,
                stored,
            });
        }
        Ok(())
    }

    fn write_placed<'a>(
        &mut self,
        records: impl Iterator<Item = RegionRecord<'a>> + Clone,
        sync: SynchronousWrites,
    ) -> Result<(), RegionError> {
        for (record, placed) in records.clone().zip(&self.placed) {
            if placed.stored == Stored::External {
                self.write_external(record.pos, &record.payload.bytes, sync)?;
            }
        }
        self.writable()
            .map_err(|source| self.error(RegionErrorKind::Io(source)))?;
        let mut end = self.len;
        let written = self.handle.file().map_or_else(
            || Err(no_handle()),
            |file| {
                for (record, placed) in records.zip(&self.placed) {
                    let record_end = write_record_bytes(file, record.payload, placed)?;
                    end = end.max(record_end);
                }
                if sync == SynchronousWrites::On {
                    file.sync_all()?;
                }
                Ok(())
            },
        );
        self.len = end;
        written.map_err(|source| self.error(RegionErrorKind::Io(source)))
    }

    fn commit_placed(&mut self, sync: SynchronousWrites) -> Result<WrittenBatch, RegionError> {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |duration| {
                u32::try_from(duration.as_secs()).unwrap_or(u32::MAX)
            });
        let created = self.directory_entry == DirectoryEntry::Unforced;
        self.next_header.clone_from(&self.bytes);
        for &slot in &self.damaged {
            put_be(&mut self.next_header, slot * 4, 0);
        }
        for placed in &self.placed {
            let entry = (placed.record.sector << 8) | placed.record.count;
            put_be(&mut self.next_header, placed.slot * 4, entry);
            put_be(&mut self.next_header, SECTOR_BYTES + placed.slot * 4, now);
        }
        let header = self.handle.file().map_or_else(
            || Err(no_handle()),
            |file| {
                write_at(file, 0, &self.next_header)?;
                if sync == SynchronousWrites::On {
                    file.sync_all()?;
                    if created {
                        force_directory(self.directory())?;
                    }
                }
                Ok(())
            },
        );
        header.map_err(|source| self.error(RegionErrorKind::Io(source)))?;
        mem::swap(&mut self.bytes, &mut self.next_header);
        self.damaged.clear();
        let placed = mem::take(&mut self.placed);
        self.failed
            .retain(|failed| placed.iter().all(|placed| placed.slot != failed.slot));
        self.directory_entry = DirectoryEntry::Forced;
        let mut removed = false;
        let mut external = false;
        let mut failed_deletes = Vec::new();
        for placed in &placed {
            match placed.stored {
                Stored::External => external = true,
                Stored::InRegion => {
                    let path = self.external_path(placed.pos);
                    match fs::remove_file(&path) {
                        Ok(()) => removed = true,
                        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                        Err(source) => failed_deletes.push(RegionError {
                            path,
                            kind: RegionErrorKind::Io(source),
                        }),
                    }
                }
            }
        }
        self.placed = placed;
        self.placed.clear();
        let deferred = sync == SynchronousWrites::Off;
        Ok(WrittenBatch {
            unforced: Unforced {
                region_file: deferred,
                external_file: deferred && external,
                directory: removed || (deferred && (external || created)),
            },
            failed_deletes,
        })
    }

    fn external_path(&self, pos: ColumnPos) -> PathBuf {
        self.directory().join(format!("c.{}.{}.mcc", pos.x, pos.z))
    }

    fn directory(&self) -> &Path {
        self.path
            .parent()
            .filter(|directory| !directory.as_os_str().is_empty())
            .unwrap_or(Path::new("."))
    }

    fn error(&self, kind: RegionErrorKind) -> RegionError {
        RegionError {
            path: self.path.clone(),
            kind,
        }
    }

    fn write_external(
        &self,
        pos: ColumnPos,
        payload: &[u8],
        sync: SynchronousWrites,
    ) -> Result<(), RegionError> {
        let target = self.external_path(pos);
        let at = |source: io::Error| RegionError {
            path: target.clone(),
            kind: RegionErrorKind::Io(source),
        };
        let temp = temp_path(&target).map_err(at)?;
        let written = File::create(&temp)
            .and_then(|mut file| {
                file.write_all(payload)?;
                if sync == SynchronousWrites::On {
                    file.sync_all()?;
                }
                Ok(())
            })
            .and_then(|()| fs::rename(&temp, &target));
        if let Err(error) = written {
            let _ = fs::remove_file(&temp);
            return Err(at(error));
        }
        if sync == SynchronousWrites::On {
            force_directory(self.directory()).map_err(at)?;
        }
        Ok(())
    }

    fn writable(&mut self) -> io::Result<()> {
        let handle = mem::replace(&mut self.handle, Handle::New);
        self.handle = match handle {
            Handle::New => {
                let mut file = OpenOptions::new()
                    .read(true)
                    .write(true)
                    .create(true)
                    .truncate(false)
                    .open(&self.path)?;
                file.write_all(&self.bytes)?;
                Handle::ReadWrite(file)
            }
            Handle::Read(file) => {
                match OpenOptions::new().read(true).write(true).open(&self.path) {
                    Ok(writable) => Handle::ReadWrite(writable),
                    Err(error) => {
                        self.handle = Handle::Read(file);
                        return Err(error);
                    }
                }
            }
            writable @ Handle::ReadWrite(_) => writable,
        };
        Ok(())
    }

    fn collect_used(&mut self) {
        let sector_bytes = SECTOR_BYTES as u64;
        let file_sectors =
            self.len / sector_bytes + u64::from(!self.len.is_multiple_of(sector_bytes));
        let mut used = mem::take(&mut self.used);
        let mut damaged = mem::take(&mut self.damaged);
        used.clear();
        damaged.clear();
        let headed = (0..SLOTS).filter_map(|slot| {
            let entry = self.header_entry(slot) as u32;
            let record = Record {
                sector: entry >> 8,
                count: entry & 0xff,
            };
            if entry == 0 {
                return None;
            }
            if record.sector < HEADER_SECTORS
                || record.count == 0
                || u64::from(record.sector) >= file_sectors
            {
                damaged.push(slot);
                return None;
            }
            Some(record)
        });
        used.extend(headed.chain(self.failed.iter().map(|failed| failed.record)));
        self.used = used;
        self.damaged = damaged;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RecordLocation {
    Inline,
    External,
}

struct StoredPayload {
    method: u8,
    location: RecordLocation,
    bytes: Vec<u8>,
    start: usize,
    end: usize,
}

impl StoredPayload {
    fn payload(&self) -> &[u8] {
        self.bytes.get(self.start..self.end).unwrap_or_default()
    }
}

fn select_method(payload: &[u8]) -> Option<RecordMethod> {
    if payload.starts_with(b"LZ4Block") {
        return Some(RecordMethod::Lz4);
    }
    let &[first, second, ..] = payload else {
        return None;
    };
    if u16::from_be_bytes([first, second]) % 31 == 0 && first & 0x0f == 8 {
        return Some(RecordMethod::Zlib);
    }
    if [first, second] == [0x1f, 0x8b] {
        return Some(RecordMethod::Gzip);
    }
    None
}

fn record_method(id: u8, x: i32, z: i32) -> Result<RecordMethod, RegionErrorKind> {
    match (RecordMethod::from_id(id), id) {
        (Some(method), _) => Ok(method),
        (None, 127) => Err(RegionErrorKind::CustomCompression { x, z }),
        (None, id) => Err(RegionErrorKind::UnknownCompression { x, z, id }),
    }
}

fn absence_or(source: io::Error, path: &Path) -> io::Error {
    if is_absent(path) {
        io::ErrorKind::NotFound.into()
    } else {
        source
    }
}

fn is_absent(path: &Path) -> bool {
    fs::metadata(path).is_err_and(|error| error.kind() == io::ErrorKind::NotFound)
}

fn read_sectors(mut file: &File, record: Record) -> std::io::Result<Vec<u8>> {
    let len = u64::from(record.count) * SECTOR_BYTES as u64;
    let mut bytes = Vec::with_capacity(usize::try_from(len).unwrap_or(0));
    file.seek(SeekFrom::Start(
        u64::from(record.sector) * SECTOR_BYTES as u64,
    ))?;
    file.take(len).read_to_end(&mut bytes)?;
    Ok(bytes)
}

fn first_fit(used: &[Record], count: u32) -> Option<u32> {
    let mut candidate = HEADER_SECTORS;
    for record in used {
        if record.sector >= candidate.saturating_add(count) {
            break;
        }
        candidate = candidate.max(record.sector.saturating_add(record.count));
    }
    (candidate <= MAX_FIRST_SECTOR).then_some(candidate)
}

fn region_full() -> io::Error {
    io::Error::new(
        io::ErrorKind::StorageFull,
        "the record does not fit the sector range of a region file",
    )
}

fn no_handle() -> io::Error {
    io::Error::new(io::ErrorKind::NotFound, "the region file is not open")
}

fn write_at(mut file: &File, offset: usize, bytes: &[u8]) -> io::Result<()> {
    file.seek(SeekFrom::Start(offset as u64))?;
    file.write_all(bytes)
}

fn write_record_bytes(
    mut file: &File,
    payload: &RecordPayload,
    placed: &PlacedRecord,
) -> io::Result<u64> {
    let compression = payload.compression.id();
    let (version, body): (u8, &[u8]) = match placed.stored {
        Stored::External => (compression | EXTERNAL_STREAM_FLAG, &[]),
        Stored::InRegion => (compression, &payload.bytes),
    };
    let length = i32::try_from(body.len() + 1).map_err(|_| region_full())?;
    let mut head = [0; CHUNK_HEADER_BYTES];
    if let Some(bytes) = head.first_chunk_mut::<4>() {
        *bytes = length.to_be_bytes();
    }
    if let Some(byte) = head.get_mut(4) {
        *byte = version;
    }
    let start = u64::from(placed.record.sector) * SECTOR_BYTES as u64;
    let end = start + u64::from(placed.record.count) * SECTOR_BYTES as u64;
    let used = (head.len() + body.len()) as u64;
    let padding = usize::try_from(end.saturating_sub(start).saturating_sub(used)).unwrap_or(0);
    file.seek(SeekFrom::Start(start))?;
    file.write_all(&head)?;
    file.write_all(body)?;
    file.write_all(PADDING.get(..padding).unwrap_or(&[]))?;
    Ok(end)
}

#[derive(Debug)]
pub struct HeldHeader {
    path: PathBuf,
    bytes: Vec<u8>,
    failed: Vec<PlacedRecord>,
    directory_entry: DirectoryEntry,
}

impl From<RegionFile> for HeldHeader {
    fn from(region: RegionFile) -> Self {
        Self {
            path: region.path,
            bytes: region.bytes,
            failed: region.failed,
            directory_entry: region.directory_entry,
        }
    }
}

impl HeldHeader {
    pub fn reopen(&self) -> Result<RegionFile, RegionError> {
        let mut region = RegionFile::open(&self.path)?;
        region.directory_entry = self.directory_entry;
        region.bytes.clone_from(&self.bytes);
        region.failed.clone_from(&self.failed);
        Ok(region)
    }
}

pub(crate) fn be_i32(bytes: &[u8], at: usize) -> Option<i32> {
    bytes
        .get(at..)?
        .first_chunk()
        .copied()
        .map(i32::from_be_bytes)
}

fn put_be(bytes: &mut [u8], at: usize, value: u32) {
    if let Some(slot) = bytes.get_mut(at..).and_then(<[u8]>::first_chunk_mut) {
        *slot = value.to_be_bytes();
    }
}

fn slot_index(pos: ColumnPos) -> usize {
    (RegionPos::local_z(pos) * REGION_SIDE + RegionPos::local_x(pos)) as usize
}

fn parse_region_name(path: &Path) -> Option<RegionPos> {
    let name = path.file_name()?.to_str()?;
    let ["r", x, z, "mca"] = name.split('.').collect::<Vec<_>>()[..] else {
        return None;
    };
    Some(RegionPos::new(x.parse().ok()?, z.parse().ok()?))
}

pub(crate) fn decompress(
    method: RecordMethod,
    payload: &[u8],
    x: i32,
    z: i32,
) -> Result<Vec<u8>, RegionErrorKind> {
    let mut out = Vec::new();
    let read =
        |mut reader: Box<dyn Read + '_>, out: &mut Vec<u8>| reader.read_to_end(out).map(drop);
    let result = match method {
        RecordMethod::Gzip => read(Box::new(GzDecoder::new(payload)), &mut out),
        RecordMethod::Zlib => read(Box::new(ZlibDecoder::new(payload)), &mut out),
        RecordMethod::Uncompressed => read(Box::new(payload), &mut out),
        RecordMethod::Lz4 => read(Box::new(Lz4BlockInput::new(payload)), &mut out),
    };
    result.map_err(|source| RegionErrorKind::Decompress { x, z, source })?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{HeldHeader, RecordPayload, RegionRecord, SynchronousWrites};

    fn deflated(nbt: &[u8]) -> RecordPayload {
        RecordPayload::compress(nbt, crate::RecordCompression::Zlib).unwrap()
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("mcrs-anvil-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn noise(len: usize, seed: u64) -> Vec<u8> {
        let mut state = 0x9e37_79b9_7f4a_7c15u64 ^ seed;
        (0..len)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                (state >> 32) as u8
            })
            .collect()
    }

    fn entry(region: &RegionFile, pos: ColumnPos) -> Record {
        let entry = region.header_entry(slot_index(pos)) as u32;
        Record {
            sector: entry >> 8,
            count: entry & 0xff,
        }
    }

    #[test]
    fn a_damaged_entry_does_not_stop_a_record_write_of_another_slot() {
        let dir = temp_dir("damaged-entry");
        let path = dir.join("r.0.0.mca");
        let (kept, broken, replaced) = (
            ColumnPos::new(0, 0),
            ColumnPos::new(1, 0),
            ColumnPos::new(2, 0),
        );
        let mut bytes = vec![0u8; HEADER_BYTES];
        let mut record = Vec::new();
        record.extend_from_slice(&2i32.to_be_bytes());
        record.extend_from_slice(&[3, 7]);
        record.resize(SECTOR_BYTES, 0);
        bytes.extend_from_slice(&record);
        put_be(&mut bytes, slot_index(kept) * 4, (HEADER_SECTORS << 8) | 1);
        put_be(&mut bytes, slot_index(broken) * 4, (900 << 8) | 1);
        std::fs::write(&path, bytes).unwrap();

        RegionFile::open(&path)
            .unwrap()
            .write_record(replaced, &deflated(&[1]), SynchronousWrites::Off)
            .unwrap();

        let region = RegionFile::open(&path).unwrap();
        assert_eq!(region.read_nbt(kept).unwrap(), Some(vec![7]));
        assert_eq!(region.read_nbt(replaced).unwrap(), Some(vec![1]));
        assert_eq!(entry(&region, replaced).sector, HEADER_SECTORS + 1);
        assert_eq!(region.header_entry(slot_index(broken)), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_handle_reads_the_new_layout_after_an_in_place_write() {
        let dir = temp_dir("inplace");
        let path = dir.join("r.0.0.mca");
        let (first, second) = (ColumnPos::new(0, 0), ColumnPos::new(1, 0));
        let mut region = RegionFile::create(RegionPos::new(0, 0), &path);
        region
            .write_record(first, &deflated(&[1]), SynchronousWrites::Off)
            .unwrap();
        region
            .write_record(second, &deflated(&[2]), SynchronousWrites::Off)
            .unwrap();

        region
            .write_record(first, &deflated(&noise(20_000, 0)), SynchronousWrites::Off)
            .unwrap();

        assert_eq!(region.read_nbt(second).unwrap(), Some(vec![2]));
        assert_eq!(region.read_nbt(first).unwrap(), Some(noise(20_000, 0)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_in_place_write_to_an_opened_file_holds_only_the_header() {
        let dir = temp_dir("inplace_held");
        let path = dir.join("r.0.0.mca");
        let (first, second) = (ColumnPos::new(0, 0), ColumnPos::new(1, 0));
        let mut created = RegionFile::create(RegionPos::new(0, 0), &path);
        for (pos, seed) in [(first, 1), (second, 2)] {
            created
                .write_record(pos, &deflated(&noise(6_000, seed)), SynchronousWrites::On)
                .unwrap();
        }

        let mut region = RegionFile::open(&path).unwrap();
        region
            .write_record(first, &deflated(&noise(5_000, 3)), SynchronousWrites::On)
            .unwrap();
        assert_eq!(region.bytes_held(), 2 * SECTOR_BYTES);

        let reopened = RegionFile::open(&path).unwrap();
        assert_eq!(reopened.bytes_held(), 2 * SECTOR_BYTES);
        assert_eq!(reopened.read_nbt(first).unwrap(), Some(noise(5_000, 3)));
        assert_eq!(reopened.read_nbt(second).unwrap(), Some(noise(6_000, 2)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_record_takes_the_first_free_run_and_reuses_sectors_freed_by_a_header() {
        let dir = temp_dir("first-fit");
        let path = dir.join("r.0.0.mca");
        let [a, b, c, d] = [0, 1, 2, 3].map(|x| ColumnPos::new(x, 0));
        let small = 10;
        let two_sectors = 5_000;
        let steps = [
            (
                a,
                small,
                Record {
                    sector: 2,
                    count: 1,
                },
            ),
            (
                b,
                small,
                Record {
                    sector: 3,
                    count: 1,
                },
            ),
            (
                a,
                two_sectors,
                Record {
                    sector: 4,
                    count: 2,
                },
            ),
            (
                c,
                small,
                Record {
                    sector: 2,
                    count: 1,
                },
            ),
            (
                b,
                two_sectors,
                Record {
                    sector: 6,
                    count: 2,
                },
            ),
            (
                d,
                small,
                Record {
                    sector: 3,
                    count: 1,
                },
            ),
        ];
        let mut region = RegionFile::create(RegionPos::new(0, 0), &path);
        for (step, (pos, len, expected)) in steps.into_iter().enumerate() {
            region
                .write_record(
                    pos,
                    &deflated(&noise(len, step as u64)),
                    SynchronousWrites::Off,
                )
                .unwrap();
            assert_eq!(entry(&region, pos), expected, "step {step}");
        }

        let reopened = RegionFile::open(&path).unwrap();
        let placed: Vec<Record> = [a, b, c, d].map(|pos| entry(&reopened, pos)).to_vec();
        assert_eq!(
            placed,
            [
                Record {
                    sector: 4,
                    count: 2
                },
                Record {
                    sector: 6,
                    count: 2
                },
                Record {
                    sector: 2,
                    count: 1
                },
                Record {
                    sector: 3,
                    count: 1
                },
            ]
        );
        assert_eq!(reopened.read_nbt(a).unwrap(), Some(noise(two_sectors, 2)));
        assert_eq!(reopened.read_nbt(d).unwrap(), Some(noise(small, 5)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_record_of_a_batch_never_takes_the_sectors_that_another_record_of_it_frees() {
        let dir = temp_dir("batch-sectors");
        let path = dir.join("r.0.0.mca");
        let [a, b, c, d] = [0, 1, 2, 3].map(|x| ColumnPos::new(x, 0));
        let mut region = RegionFile::create(RegionPos::new(0, 0), &path);
        for pos in [a, b] {
            region
                .write_record(pos, &deflated(b"first"), SynchronousWrites::Off)
                .unwrap();
        }
        let (newer, added) = (deflated(b"newer"), deflated(b"added"));
        region
            .write_batch(
                [
                    RegionRecord {
                        pos: a,
                        payload: &newer,
                    },
                    RegionRecord {
                        pos: c,
                        payload: &added,
                    },
                ],
                SynchronousWrites::On,
            )
            .unwrap();
        assert_eq!(
            [a, c].map(|pos| entry(&region, pos).sector),
            [HEADER_SECTORS + 2, HEADER_SECTORS + 3]
        );
        region
            .write_record(d, &deflated(b"later"), SynchronousWrites::Off)
            .unwrap();
        assert_eq!(entry(&region, d).sector, HEADER_SECTORS);

        let reopened = RegionFile::open(&path).unwrap();
        assert_eq!(reopened.read_nbt(a).unwrap(), Some(b"newer".to_vec()));
        assert_eq!(reopened.read_nbt(b).unwrap(), Some(b"first".to_vec()));
        assert_eq!(reopened.read_nbt(c).unwrap(), Some(b"added".to_vec()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_slot_reads_its_old_record_until_the_header_of_its_write() {
        let dir = temp_dir("interrupted");
        let path = dir.join("r.0.0.mca");
        let pos = ColumnPos::new(4, 7);
        let mut region = RegionFile::create(RegionPos::new(0, 0), &path);
        region
            .write_record(pos, &deflated(b"old"), SynchronousWrites::On)
            .unwrap();

        let payload = deflated(&noise(9_000, 1));
        region
            .write_batch_data(
                [RegionRecord {
                    pos,
                    payload: &payload,
                }],
                SynchronousWrites::On,
            )
            .unwrap();
        assert_eq!(region.read_nbt(pos).unwrap(), Some(b"old".to_vec()));
        let crashed = RegionFile::open(&path).unwrap();
        assert_eq!(crashed.read_nbt(pos).unwrap(), Some(b"old".to_vec()));

        region.commit_batch(SynchronousWrites::On).unwrap();
        let reopened = RegionFile::open(&path).unwrap();
        assert_eq!(reopened.read_nbt(pos).unwrap(), Some(noise(9_000, 1)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_failed_header_write_keeps_the_old_and_the_new_sectors_until_the_slot_is_written_again() {
        let dir = temp_dir("failed-header");
        let path = dir.join("r.0.0.mca");
        let (kept, other, last) = (
            ColumnPos::new(0, 0),
            ColumnPos::new(1, 0),
            ColumnPos::new(2, 0),
        );
        let mut region = RegionFile::create(RegionPos::new(0, 0), &path);
        region
            .write_record(kept, &deflated(b"old"), SynchronousWrites::Off)
            .unwrap();
        let new = deflated(b"new");
        region
            .write_batch_data(
                [RegionRecord {
                    pos: kept,
                    payload: &new,
                }],
                SynchronousWrites::Off,
            )
            .unwrap();
        region.handle = Handle::Read(File::open(&path).unwrap());
        assert!(region.commit_batch(SynchronousWrites::Off).is_err());
        assert!(region.has_failed_records());

        region.handle = Handle::ReadWrite(
            std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .open(&path)
                .unwrap(),
        );
        region
            .write_record(other, &deflated(b"other"), SynchronousWrites::Off)
            .unwrap();

        let reopened = RegionFile::open(&path).unwrap();
        assert_eq!(reopened.read_nbt(kept).unwrap(), Some(b"old".to_vec()));
        assert_eq!(reopened.read_nbt(other).unwrap(), Some(b"other".to_vec()));
        assert_eq!(entry(&reopened, kept).sector, HEADER_SECTORS);
        assert_eq!(entry(&reopened, other).sector, HEADER_SECTORS + 2);

        region
            .write_record(kept, &deflated(b"newer"), SynchronousWrites::Off)
            .unwrap();
        assert_eq!(entry(&region, kept).sector, HEADER_SECTORS + 3);
        assert!(!region.has_failed_records());
        region
            .write_record(last, &deflated(b"last"), SynchronousWrites::Off)
            .unwrap();
        assert_eq!(entry(&region, last).sector, HEADER_SECTORS);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_shorter_than_the_header_opens_with_no_records_and_takes_a_write() {
        let dir = temp_dir("short-header");
        let path = dir.join("r.0.0.mca");
        let pos = ColumnPos::new(3, 4);
        for len in [0, 100, SECTOR_BYTES, HEADER_BYTES - 1] {
            std::fs::write(&path, vec![0u8; len]).unwrap();
            let mut region = RegionFile::open(&path).unwrap();
            assert_eq!(region.present().count(), 0, "{len} bytes");
            assert_eq!(region.read_nbt(pos).unwrap(), None, "{len} bytes");

            region
                .write_record(pos, &deflated(b"column"), SynchronousWrites::Off)
                .unwrap();

            let reopened = RegionFile::open(&path).unwrap();
            assert_eq!(
                reopened.read_nbt(pos).unwrap(),
                Some(b"column".to_vec()),
                "{len} bytes"
            );
            assert_eq!(entry(&reopened, pos).sector, HEADER_SECTORS, "{len} bytes");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_short_last_sector_reads_up_to_the_record_length() {
        let dir = temp_dir("short-sector");
        let path = dir.join("r.0.0.mca");
        let pos = ColumnPos::new(0, 0);
        let payload = noise(100, 3);
        let mut bytes = vec![0u8; HEADER_BYTES];
        put_be(&mut bytes, 0, (HEADER_SECTORS << 8) | 1);
        bytes.extend_from_slice(&(payload.len() as i32 + 1).to_be_bytes());
        bytes.push(3);
        bytes.extend_from_slice(&payload);
        let record_end = bytes.len();
        for (len, read) in [(record_end, Some(payload.clone())), (record_end - 1, None)] {
            std::fs::write(&path, &bytes[..len]).unwrap();
            let result = RegionFile::open(&path).unwrap().read_nbt(pos);
            match read {
                Some(payload) => assert_eq!(result.unwrap(), Some(payload), "{len} bytes"),
                None => assert!(
                    matches!(result, Err(RegionErrorKind::PayloadLength { .. })),
                    "{len} bytes: {result:?}"
                ),
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_record_past_255_sectors_moves_to_its_external_file_and_back() {
        let dir = temp_dir("external");
        let path = dir.join("r.-1.0.mca");
        let pos = ColumnPos::new(-3, 5);
        let mcc = dir.join("c.-3.5.mcc");
        let mut region = RegionFile::create(RegionPos::new(-1, 0), &path);

        let fits = noise(255 * SECTOR_BYTES - 1_000, 0);
        let unforced = region
            .write_record(pos, &deflated(&fits), SynchronousWrites::Off)
            .unwrap()
            .unforced;
        assert_eq!(entry(&region, pos).count, 255);
        assert!(!mcc.exists());
        assert!(unforced.region_file && !unforced.external_file);

        let past = noise(255 * SECTOR_BYTES, 1);
        let unforced = region
            .write_record(pos, &deflated(&past), SynchronousWrites::Off)
            .unwrap()
            .unforced;
        assert_eq!(entry(&region, pos).count, 1);
        assert!(mcc.is_file());
        assert!(unforced.external_file && unforced.directory);
        assert_eq!(region.read_nbt(pos).unwrap(), Some(past));

        let unforced = region
            .write_record(pos, &deflated(b"small"), SynchronousWrites::On)
            .unwrap()
            .unforced;
        assert!(!mcc.exists());
        assert_eq!(
            unforced,
            crate::Unforced {
                region_file: false,
                external_file: false,
                directory: true,
            }
        );
        assert_eq!(region.read_nbt(pos).unwrap(), Some(b"small".to_vec()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_failed_delete_of_an_external_file_does_not_fail_its_batch_and_a_later_write_retries_it() {
        let dir = temp_dir("failed-delete");
        let path = dir.join("r.0.0.mca");
        let pos = ColumnPos::new(1, 2);
        let mut region = RegionFile::create(RegionPos::new(0, 0), &path);
        let mcc = region.external_path(pos);
        std::fs::create_dir_all(mcc.join("blocker")).unwrap();

        let written = region
            .write_record(pos, &deflated(b"first"), SynchronousWrites::Off)
            .unwrap();
        assert_eq!(written.failed_deletes.len(), 1);
        assert_eq!(written.failed_deletes[0].path, mcc);
        assert_eq!(region.read_nbt(pos).unwrap(), Some(b"first".to_vec()));

        std::fs::remove_dir_all(&mcc).unwrap();
        std::fs::write(&mcc, b"stale").unwrap();
        let written = region
            .write_record(pos, &deflated(b"second"), SynchronousWrites::Off)
            .unwrap();
        assert!(written.failed_deletes.is_empty());
        assert!(written.unforced.directory);
        assert!(!mcc.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_region_file_that_a_failed_batch_made_keeps_its_directory_unforced_after_a_reopen() {
        let dir = temp_dir("made-by-failed-batch");
        let path = dir.join("r.0.0.mca");
        let pos = ColumnPos::new(0, 0);
        let mut region = RegionFile::create(RegionPos::new(0, 0), &path);
        let first = deflated(b"first");
        region
            .write_batch_data(
                [RegionRecord {
                    pos,
                    payload: &first,
                }],
                SynchronousWrites::Off,
            )
            .unwrap();
        region.handle = Handle::Read(File::open(&path).unwrap());
        assert!(region.commit_batch(SynchronousWrites::Off).is_err());

        let mut reopened = HeldHeader::from(region).reopen().unwrap();
        let written = reopened
            .write_record(pos, &deflated(b"second"), SynchronousWrites::Off)
            .unwrap();
        assert!(written.unforced.directory);
        let written = reopened
            .write_record(pos, &deflated(b"third"), SynchronousWrites::Off)
            .unwrap();
        assert!(!written.unforced.directory);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
