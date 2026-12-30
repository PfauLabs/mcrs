use std::io::Read;

use crate::ZipError;

const LOCAL_HEADER: u32 = 0x0403_4b50;
const LOCAL_HEADER_LEN: usize = 30;
const CENTRAL_HEADER_LEN: usize = 46;
const MAX_PREALLOCATED: usize = 64 << 20;

pub(crate) fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    bytes
        .get(at..)?
        .first_chunk()
        .copied()
        .map(u16::from_le_bytes)
}

pub(crate) fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    bytes
        .get(at..)?
        .first_chunk()
        .copied()
        .map(u32::from_le_bytes)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub offset: u64,
    pub method: u16,
    pub crc32: u32,
    pub compressed: u64,
    pub size: u64,
}

pub(crate) struct Record {
    pub(crate) entry: Entry,
    pub(crate) len: usize,
}

impl Record {
    pub(crate) fn read(bytes: &[u8]) -> Option<Self> {
        let field = |at| u16_at(bytes, at).map(usize::from);
        let name_end = CENTRAL_HEADER_LEN.checked_add(field(28)?)?;
        let len = name_end.checked_add(field(30)?)?.checked_add(field(32)?)?;
        let name = std::str::from_utf8(bytes.get(CENTRAL_HEADER_LEN..name_end)?).ok()?;
        let entry = Entry {
            name: name.to_owned(),
            offset: u64::from(u32_at(bytes, 42)?),
            method: u16_at(bytes, 10)?,
            crc32: u32_at(bytes, 16)?,
            compressed: u64::from(u32_at(bytes, 20)?),
            size: u64::from(u32_at(bytes, 24)?),
        };
        Some(Self { entry, len })
    }
}

impl Entry {
    pub fn inflate(&self, local: &[u8]) -> Result<Vec<u8>, ZipError> {
        let packed = Packed {
            method: self.method,
            crc32: self.crc32,
            compressed: self.compressed,
            size: self.size,
        };
        inflate(&self.name, packed, local)
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Packed {
    pub(crate) method: u16,
    pub(crate) crc32: u32,
    pub(crate) compressed: u64,
    pub(crate) size: u64,
}

pub(crate) fn inflate(name: &str, packed: Packed, local: &[u8]) -> Result<Vec<u8>, ZipError> {
    let name = || name.to_owned();
    let (Some(LOCAL_HEADER), Some(name_len), Some(extra_len)) =
        (u32_at(local, 0), u16_at(local, 26), u16_at(local, 28))
    else {
        return Err(ZipError::NoLocalHeader { name: name() });
    };
    let data = LOCAL_HEADER_LEN
        .checked_add(usize::from(name_len))
        .and_then(|start| start.checked_add(usize::from(extra_len)))
        .zip(usize::try_from(packed.compressed).ok())
        .and_then(|(start, compressed)| local.get(start..start.checked_add(compressed)?))
        .ok_or_else(|| ZipError::EntryTruncated { name: name() })?;
    let size = usize::try_from(packed.size).map_err(|_| ZipError::BadChecksum { name: name() })?;
    let mut bytes = Vec::with_capacity(size.min(MAX_PREALLOCATED));
    match packed.method {
        0 => bytes.extend_from_slice(data),
        8 => {
            flate2::read::DeflateDecoder::new(data)
                .take(packed.size.saturating_add(1))
                .read_to_end(&mut bytes)
                .map_err(|source| ZipError::Inflate {
                    name: name(),
                    source,
                })?;
        }
        method => {
            return Err(ZipError::UnknownMethod {
                name: name(),
                method,
            });
        }
    }
    let mut crc = flate2::Crc::new();
    crc.update(&bytes);
    if crc.sum() != packed.crc32 || bytes.len() != size {
        return Err(ZipError::BadChecksum { name: name() });
    }
    Ok(bytes)
}
