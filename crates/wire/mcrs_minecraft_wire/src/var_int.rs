use std::io::Write;
use std::ops::{Deref, DerefMut};

use crate::take::take;
use crate::{Decode, Encode, ErrorKind, Result};

#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(transparent))]
#[repr(transparent)]
pub struct VarInt(pub i32);

impl Deref for VarInt {
    type Target = i32;

    fn deref(&self) -> &i32 {
        &self.0
    }
}

impl DerefMut for VarInt {
    fn deref_mut(&mut self) -> &mut i32 {
        &mut self.0
    }
}

impl From<i32> for VarInt {
    fn from(value: i32) -> Self {
        VarInt(value)
    }
}

impl From<VarInt> for i32 {
    fn from(value: VarInt) -> Self {
        value.0
    }
}

impl From<u8> for VarInt {
    fn from(value: u8) -> Self {
        VarInt(i32::from(value))
    }
}

impl VarInt {
    pub const MAX_SIZE: usize = 5;

    pub const fn written_size(self) -> usize {
        match self.0 {
            0 => 1,
            n => (31 - n.leading_zeros() as usize) / 7 + 1,
        }
    }
}

impl Encode for VarInt {
    fn encode(&self, mut w: impl Write) -> Result<()> {
        let x = self.0 as u64;
        let stage1 = (x & 0x000000000000007f)
            | ((x & 0x0000000000003f80) << 1)
            | ((x & 0x00000000001fc000) << 2)
            | ((x & 0x000000000fe00000) << 3)
            | ((x & 0x00000000f0000000) << 4);

        let leading = stage1.leading_zeros();

        let unused_bytes = (leading - 1) >> 3;
        let bytes_needed = 8 - unused_bytes;

        let msbs = 0x8080808080808080;
        let msbmask = 0xffffffffffffffff >> (((8 - bytes_needed + 1) << 3) - 1);

        let merged = stage1 | (msbs & msbmask);
        let bytes = merged.to_le_bytes();

        // SAFETY: `stage1` uses at most 36 bits, so `bytes_needed` is between 1 and 5 of 8 bytes.
        w.write_all(unsafe { bytes.get_unchecked(..bytes_needed as usize) })?;

        Ok(())
    }
}

impl Decode<'_> for VarInt {
    #[inline]
    fn decode(r: &mut &[u8]) -> Result<Self> {
        match r.split_first() {
            Some((&byte, rest)) if byte & 0b1000_0000 == 0 => {
                *r = rest;
                Ok(VarInt(i32::from(byte)))
            }
            _ => Self::decode_long(r),
        }
    }
}

impl VarInt {
    fn decode_long(r: &mut &[u8]) -> Result<Self> {
        let mut val = 0;
        for i in 0..Self::MAX_SIZE {
            let [byte] = take(r)?;
            if i == Self::MAX_SIZE - 1 && (byte & 0b0111_0000 != 0) {
                return Err(ErrorKind::VarIntTooLong.into());
            }
            val |= (i32::from(byte) & 0b01111111) << (i * 7);
            if byte & 0b10000000 == 0 {
                return Ok(VarInt(val));
            }
        }
        Err(ErrorKind::VarIntTooLong.into())
    }
}
