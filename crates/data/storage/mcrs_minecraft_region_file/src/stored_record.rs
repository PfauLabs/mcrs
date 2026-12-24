use std::io::{self, Read};
use std::path::PathBuf;

use flate2::read::{GzDecoder, ZlibDecoder};
use lz4_java_wrc::Lz4BlockInput;
use mcrs_voxel::ColumnPos;

use crate::record_method::{MethodRecovery, RecordMethod};
use crate::record_read::RecordRead;
use crate::region_error::{RegionError, RegionErrorKind};

const LZ4_HEADER_BYTES: usize = 21;
const LZ4_MAGIC: &[u8; 8] = b"LZ4Block";
const MAX_FIRST_CAPACITY: usize = 16 << 20;
const DEFLATE_RATIO: usize = 18;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RecordLocation {
    Inline,
    External,
}

pub(crate) struct StoredPayload {
    pub(crate) method: u8,
    pub(crate) location: RecordLocation,
    pub(crate) bytes: Vec<u8>,
    pub(crate) start: usize,
    pub(crate) end: usize,
}

impl StoredPayload {
    pub(crate) fn payload(&self) -> &[u8] {
        self.bytes.get(self.start..self.end).unwrap_or_default()
    }
}

#[derive(Debug)]
pub struct StoredRecord {
    path: PathBuf,
    pos: ColumnPos,
    stored: StoredPayload,
}

impl std::fmt::Debug for StoredPayload {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StoredPayload")
            .field("method", &self.method)
            .field("location", &self.location)
            .field("len", &self.payload().len())
            .finish()
    }
}

impl StoredRecord {
    pub(crate) fn new(path: PathBuf, pos: ColumnPos, stored: StoredPayload) -> Self {
        Self { path, pos, stored }
    }

    pub fn decode<T, E>(
        &self,
        parse: impl Fn(&[u8]) -> Result<Option<T>, E>,
    ) -> Result<Option<RecordRead<T>>, RegionError<E>> {
        self.decode_kind(parse).map_err(|kind| RegionError {
            path: self.path.clone(),
            kind,
        })
    }

    fn decode_kind<T, E>(
        &self,
        parse: impl Fn(&[u8]) -> Result<Option<T>, E>,
    ) -> Result<Option<RecordRead<T>>, RegionErrorKind<E>> {
        let ColumnPos { x, z } = self.pos;
        let payload = self.stored.payload();
        let decode = |method: RecordMethod| {
            decompress(method, payload, x, z)
                .map_err(RegionErrorKind::widen)
                .and_then(|bytes| parse(&bytes).map_err(RegionErrorKind::Parse))
        };
        let stub = record_method(self.stored.method, x, z).map_err(RegionErrorKind::widen)?;
        let error = match decode(stub) {
            Ok(value) => return Ok(value.map(|value| RecordRead::new(value, None))),
            Err(error) => error,
        };
        if self.stored.location == RecordLocation::Inline {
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
}

pub(crate) fn select_method(payload: &[u8]) -> Option<RecordMethod> {
    if payload.starts_with(LZ4_MAGIC) {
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

pub(crate) fn record_method(id: u8, x: i32, z: i32) -> Result<RecordMethod, RegionErrorKind> {
    match (RecordMethod::from_id(id), id) {
        (Some(method), _) => Ok(method),
        (None, 127) => Err(RegionErrorKind::CustomCompression { x, z }),
        (None, id) => Err(RegionErrorKind::UnknownCompression { x, z, id }),
    }
}

pub(crate) fn decompress(
    method: RecordMethod,
    payload: &[u8],
    x: i32,
    z: i32,
) -> Result<Vec<u8>, RegionErrorKind> {
    let capacity = first_capacity(method, payload);
    let result = match method {
        RecordMethod::Gzip => drain(GzDecoder::new(payload), capacity),
        RecordMethod::Zlib => drain(ZlibDecoder::new(payload), capacity),
        RecordMethod::Uncompressed => drain(payload, capacity),
        RecordMethod::Lz4 => drain(Lz4BlockInput::new(payload), capacity),
    };
    result.map_err(|source| RegionErrorKind::Decompress { x, z, source })
}

fn drain(mut reader: impl Read, capacity: usize) -> io::Result<Vec<u8>> {
    let mut out = Vec::with_capacity(capacity);
    reader.read_to_end(&mut out)?;
    Ok(out)
}

fn first_capacity(method: RecordMethod, payload: &[u8]) -> usize {
    let size = match method {
        RecordMethod::Uncompressed => payload.len(),
        RecordMethod::Gzip | RecordMethod::Zlib => payload.len().saturating_mul(DEFLATE_RATIO),
        RecordMethod::Lz4 => lz4_original_len(payload),
    };
    size.min(MAX_FIRST_CAPACITY)
}

fn lz4_original_len(payload: &[u8]) -> usize {
    let mut total = 0usize;
    let mut rest = payload;
    while total < MAX_FIRST_CAPACITY {
        let Some((header, after)) = rest.split_first_chunk::<LZ4_HEADER_BYTES>() else {
            break;
        };
        if !header.starts_with(LZ4_MAGIC) {
            break;
        }
        let word = |at: usize| {
            header
                .get(at..)
                .and_then(<[u8]>::first_chunk)
                .copied()
                .map(u32::from_le_bytes)
                .and_then(|word| usize::try_from(word).ok())
        };
        let (Some(compressed), Some(original)) = (word(9), word(13)) else {
            break;
        };
        total = total.saturating_add(original);
        let Some(next) = after.get(compressed..) else {
            break;
        };
        rest = next;
    }
    total
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(compressed: u32, original: u32, body: usize) -> Vec<u8> {
        let mut bytes = LZ4_MAGIC.to_vec();
        bytes.push(0x26);
        bytes.extend_from_slice(&compressed.to_le_bytes());
        bytes.extend_from_slice(&original.to_le_bytes());
        bytes.extend_from_slice(&[0; 4]);
        bytes.resize(bytes.len() + body, 0);
        bytes
    }

    #[test]
    fn the_first_capacity_of_an_lz4_record_is_the_sum_of_its_block_sizes_up_to_the_bound() {
        let two = [block(5, 65_536, 5), block(3, 100, 3), block(0, 0, 0)].concat();
        let huge = block(2, u32::MAX, 2);
        let cut = [block(5, 65_536, 5), block(9, 100, 3)].concat();
        let cases: [(&[u8], usize); 4] = [
            (&two, 65_636),
            (&huge, MAX_FIRST_CAPACITY),
            (&cut, 65_636),
            (b"LZ4Block", 0),
        ];
        for (payload, expected) in cases {
            assert_eq!(first_capacity(RecordMethod::Lz4, payload), expected);
        }
    }
}
