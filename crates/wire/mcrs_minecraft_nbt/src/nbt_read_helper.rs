use std::borrow::Cow;
use std::io::{Read, Seek, SeekFrom};

use crate::budget::{self, value_charge};
use crate::{END_ID, Error, MAX_DEPTH};

pub(crate) const READ_STEP: usize = 64 * 1024;

pub fn cautious_capacity<T>(declared: usize, max_bytes: usize) -> usize {
    declared.min(max_bytes / size_of::<T>().max(1))
}

#[derive(Debug)]
pub struct NbtReadHelper<R: Read + Seek> {
    pub(crate) reader: R,
    depth: u32,
}

impl<R: Read + Seek> NbtReadHelper<R> {
    pub fn new(r: R) -> Self {
        Self {
            reader: r,
            depth: 0,
        }
    }

    pub(crate) fn below_level(mut self, level: u32) -> Self {
        self.depth = level;
        self
    }

    pub fn push_depth(&mut self) -> Result<(), Error> {
        if self.depth >= MAX_DEPTH {
            return Err(Error::TooDeep);
        }
        self.depth += 1;
        Ok(())
    }

    pub fn pop_depth(&mut self) {
        self.depth -= 1;
    }

    pub fn skip_bytes(&mut self, count: i64) -> Result<(), Error> {
        if count > 1 {
            self.reader
                .by_ref()
                .seek(SeekFrom::Current(count - 1))
                .map_err(Error::Incomplete)?;
        }
        if count > 0 {
            self.get_u8()?;
        }
        Ok(())
    }

    #[inline]
    pub fn get_u8(&mut self) -> Result<u8, Error> {
        let mut buf = [0u8; 1];
        self.reader
            .read_exact(&mut buf)
            .map_err(Error::Incomplete)?;
        Ok(buf[0])
    }

    pub fn read_root_kind(&mut self) -> Result<u8, Error> {
        let kind = self.get_u8()?;
        budget::charge(value_charge(kind), 1)?;
        Ok(kind)
    }

    pub fn read_entry_kind(&mut self) -> Result<u8, Error> {
        let kind = self.get_u8()?;
        if kind == END_ID {
            budget::charge(1, 0)?;
        } else {
            budget::charge(1 + value_charge(kind), 1)?;
        }
        Ok(kind)
    }

    pub fn read_string_length(&mut self) -> Result<usize, Error> {
        let len = usize::from(u16::from_be_bytes(self.read_fixed()?));
        budget::charge(2 * len as u64, 0)?;
        Ok(len)
    }

    pub fn read_array_length(&mut self, element_kind: u8) -> Result<usize, Error> {
        let len = self.read_list_length()?;
        budget::charge(value_charge(element_kind).saturating_mul(len as u64), 0)?;
        Ok(len)
    }

    pub(crate) fn read_list_length(&mut self) -> Result<usize, Error> {
        let len = self.get_i32()?;
        usize::try_from(len).map_err(|_| Error::NegativeLength(len))
    }

    fn read_fixed<const N: usize>(&mut self) -> Result<[u8; N], Error> {
        let mut bytes = [0u8; N];
        self.reader
            .read_exact(&mut bytes)
            .map_err(Error::Incomplete)?;
        Ok(bytes)
    }

    #[inline]
    pub fn get_i8(&mut self) -> Result<i8, Error> {
        let mut buf = [0u8; 1];
        self.reader
            .read_exact(&mut buf)
            .map_err(Error::Incomplete)?;
        Ok(buf[0] as i8)
    }

    #[inline]
    pub fn get_i16(&mut self) -> Result<i16, Error> {
        self.read_fixed().map(i16::from_be_bytes)
    }

    #[inline]
    pub fn get_i32(&mut self) -> Result<i32, Error> {
        self.read_fixed().map(i32::from_be_bytes)
    }

    #[inline]
    pub fn get_i64(&mut self) -> Result<i64, Error> {
        self.read_fixed().map(i64::from_be_bytes)
    }

    #[inline]
    pub fn get_f32(&mut self) -> Result<f32, Error> {
        self.read_fixed()
            .map(f32::from_be_bytes)
            .map(|value| if value == 0.0 { 0.0 } else { value })
    }

    #[inline]
    pub fn get_f64(&mut self) -> Result<f64, Error> {
        self.read_fixed()
            .map(f64::from_be_bytes)
            .map(|value| if value == 0.0 { 0.0 } else { value })
    }

    pub fn read_into(&mut self, buf: &mut Vec<u8>, count: usize) -> Result<(), Error> {
        buf.clear();
        while buf.len() < count {
            let filled = buf.len();
            buf.resize(count.min(filled + READ_STEP), 0);
            self.reader
                .read_exact(buf.get_mut(filled..).unwrap_or_default())
                .map_err(Error::Incomplete)?;
        }
        Ok(())
    }

    pub fn position(&mut self) -> Result<u64, Error> {
        self.reader.stream_position().map_err(Error::Incomplete)
    }

    pub fn seek_to(&mut self, position: u64) -> Result<(), Error> {
        self.reader
            .seek(SeekFrom::Start(position))
            .map_err(Error::Incomplete)?;
        Ok(())
    }

    pub fn read_boxed_slice(&mut self, count: usize) -> Result<Box<[u8]>, Error> {
        let mut buf = Vec::with_capacity(cautious_capacity::<u8>(count, READ_STEP));
        self.read_into(&mut buf, count)?;
        Ok(buf.into())
    }
}

pub fn get_nbt_string<R: Read + Seek>(bytes: &mut NbtReadHelper<R>) -> Result<String, Error> {
    let len = bytes.read_string_length()?;
    let string_bytes = bytes.read_boxed_slice(len)?;
    Ok(decode_string(&string_bytes)?.into_owned())
}

pub fn decode_string(bytes: &[u8]) -> Result<Cow<'_, str>, Error> {
    cesu8::from_java_cesu8(bytes).map_err(|_| Error::Cesu8DecodingError)
}
