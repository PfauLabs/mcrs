use core::ops::{Deref, DerefMut};

use crate::{Decode, Encode, ErrorKind, Result, Sink};

const fn group_count(value: u64) -> usize {
    ((u64::BITS + 6 - (value | 1).leading_zeros()) / 7) as usize
}

const fn encode_groups<const N: usize>(value: u64) -> VarBytes<N> {
    let len = group_count(value);
    let mut bytes = [0; N];
    let mut rest: &mut [u8] = &mut bytes;
    let mut index = 0;
    while let Some((byte, tail)) = rest.split_first_mut() {
        *byte = (value >> (7 * index)) as u8 & 0x7f;
        index += 1;
        if index < len {
            *byte |= 0x80;
        }
        rest = tail;
    }
    VarBytes { bytes, len }
}

#[inline]
fn decode_groups(input: &mut &[u8], width: u32) -> Result<u64> {
    if let Some((&byte, rest)) = input.split_first()
        && byte < 0x80
    {
        *input = rest;
        return Ok(u64::from(byte));
    }
    decode_many_groups(input, width)
}

fn decode_many_groups(input: &mut &[u8], width: u32) -> Result<u64> {
    let max = width / 7 + 1;
    let mut value = 0;
    let mut rest = *input;
    for shift in (0..max).map(|index| 7 * index) {
        let Some((&byte, tail)) = rest.split_first() else {
            return Err(ErrorKind::UnexpectedEnd.into());
        };
        rest = tail;
        value |= u64::from(byte & 0x7f) << shift;
        if byte < 0x80 {
            if u64::from(byte) >> (width - shift).min(7) != 0 {
                break;
            }
            *input = rest;
            return Ok(value);
        }
    }
    Err(ErrorKind::VarIntTooLong.into())
}

pub struct VarBytes<const N: usize> {
    bytes: [u8; N],
    len: usize,
}

impl<const N: usize> VarBytes<N> {
    #[inline]
    pub fn as_slice(&self) -> &[u8] {
        self.bytes.get(..self.len).unwrap_or(&self.bytes)
    }
}

#[derive(Copy, Clone, PartialEq, Eq, Default, Debug, Hash, PartialOrd, Ord)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct VarInt(pub i32);

impl VarInt {
    pub const MAX_SIZE: usize = 5;

    pub const fn written_size(self) -> usize {
        group_count(self.0.cast_unsigned() as u64)
    }

    pub const fn to_bytes(self) -> VarBytes<{ Self::MAX_SIZE }> {
        encode_groups(self.0.cast_unsigned() as u64)
    }
}

impl Encode for VarInt {
    #[inline]
    fn encode(&self, out: &mut impl Sink) -> Result<()> {
        match self.0.cast_unsigned() {
            value @ 0..0x80 => out.put(&[value as u8]),
            value @ 0x80..0x4000 => out.put(&[value as u8 | 0x80, (value >> 7) as u8]),
            _ => out.put(self.to_bytes().as_slice()),
        }
        Ok(())
    }
}

impl Decode<'_> for VarInt {
    #[inline]
    fn decode(input: &mut &[u8]) -> Result<Self> {
        let value = decode_groups(input, u32::BITS)?;
        Ok(Self((value as u32).cast_signed()))
    }
}

#[derive(Copy, Clone, PartialEq, Eq, Default, Debug, Hash, PartialOrd, Ord)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct VarLong(pub i64);

impl VarLong {
    const MAX_SIZE: usize = 10;

    const fn to_bytes(self) -> VarBytes<{ Self::MAX_SIZE }> {
        encode_groups(self.0.cast_unsigned())
    }
}

impl Encode for VarLong {
    fn encode(&self, out: &mut impl Sink) -> Result<()> {
        out.put(self.to_bytes().as_slice());
        Ok(())
    }
}

impl Decode<'_> for VarLong {
    #[inline]
    fn decode(input: &mut &[u8]) -> Result<Self> {
        decode_groups(input, u64::BITS).map(|value| Self(value.cast_signed()))
    }
}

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
        Self(value)
    }
}

impl From<u8> for VarInt {
    fn from(value: u8) -> Self {
        Self(i32::from(value))
    }
}

impl From<VarInt> for i32 {
    fn from(value: VarInt) -> Self {
        value.0
    }
}

impl From<i64> for VarLong {
    fn from(value: i64) -> Self {
        Self(value)
    }
}

impl From<VarLong> for i64 {
    fn from(value: VarLong) -> Self {
        value.0
    }
}

#[inline]
pub fn encode_registry_id(id: u16, out: &mut impl Sink) -> Result<()> {
    VarInt(i32::from(id)).encode(out)
}

#[inline]
pub fn decode_registry_id(input: &mut &[u8]) -> Result<u16> {
    let VarInt(raw) = VarInt::decode(input)?;
    u16::try_from(raw).ok().ok_or_else(|| {
        ErrorKind::OutOfRange {
            what: "registry id",
            value: raw,
        }
        .into()
    })
}
