use core::ops::{Deref, DerefMut};

use crate::{Decode, Encode, Error, ErrorKind, Result, Sink};

const CONTINUATION: u64 = 0x8080_8080_8080_8080;

const fn group_count(value: u64) -> usize {
    ((u64::BITS + 6 - (value | 1).leading_zeros()) / 7) as usize
}

const fn spread_five(value: u64) -> u64 {
    (value & 0x7f)
        | ((value & 0x3f80) << 1)
        | ((value & 0x001f_c000) << 2)
        | ((value & 0x0fe0_0000) << 3)
        | ((value & 0x07_f000_0000) << 4)
}

const fn spread_eight(value: u64) -> u64 {
    let x = (value & 0x0000_0000_0fff_ffff) | ((value & 0x00ff_ffff_f000_0000) << 4);
    let x = (x & 0x0000_3fff_0000_3fff) | ((x & 0x0fff_c000_0fff_c000) << 2);
    (x & 0x007f_007f_007f_007f) | ((x & 0x3f80_3f80_3f80_3f80) << 1)
}

const fn mark(groups: u64, len: usize) -> [u8; 8] {
    (groups | (CONTINUATION & ((1 << (8 * (len - 1))) - 1))).to_le_bytes()
}

#[inline]
fn put_short(value: u64, out: &mut impl Sink) -> bool {
    if value < 0x80 {
        out.put(&[value as u8]);
    } else if value < 0x4000 {
        out.put(&[value as u8 | 0x80, (value >> 7) as u8]);
    } else {
        return false;
    }
    true
}

#[inline(never)]
fn put_three_to_five(value: u64, out: &mut impl Sink) {
    let len = group_count(value);
    out.put_prefix(&mark(spread_five(value), len), len);
}

#[inline(never)]
fn put_three_to_ten(value: u64, out: &mut impl Sink) {
    let len = group_count(value);
    let marks = CONTINUATION >> (64 - 8 * (len - 1).min(8));
    let word = (spread_eight(value) | marks).to_le_bytes();
    if len <= 8 {
        out.put_prefix(&word, len);
    } else {
        out.put(&word);
        let high = (value >> 56) as u8;
        if len == 9 {
            out.put(&[high]);
        } else {
            out.put(&[high, 1]);
        }
    }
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

#[inline]
fn decode_many_groups(input: &mut &[u8], width: u32) -> Result<u64> {
    match many_groups(input, width) {
        Some((value, rest)) => {
            *input = rest;
            Ok(value)
        }
        None => Err(many_groups_error(input, width)),
    }
}

fn many_groups(mut rest: &[u8], width: u32) -> Option<(u64, &[u8])> {
    let mut value = 0;
    for shift in (0..=width / 7).map(|index| 7 * index) {
        let byte = *rest.split_off_first()?;
        value |= u64::from(byte & 0x7f) << shift;
        if byte < 0x80 {
            let fits = u64::from(byte) >> (width - shift).min(7) == 0;
            return fits.then_some((value, rest));
        }
    }
    None
}

#[cold]
fn many_groups_error(input: &[u8], width: u32) -> Error {
    let ends = input.len() <= width as usize / 7 && input.iter().all(|byte| *byte >= 0x80);
    if ends {
        ErrorKind::UnexpectedEnd.into()
    } else {
        ErrorKind::VarIntTooLong.into()
    }
}

#[inline]
fn decode_long_groups(input: &mut &[u8]) -> Result<u64> {
    let low = |byte: &u8| u64::from(byte & 0x7f);
    let (value, rest) = match *input {
        [a, rest @ ..] if *a < 0x80 => (low(a), rest),
        [a, b, rest @ ..] if *b < 0x80 => (low(a) | (low(b) << 7), rest),
        [a, b, c, rest @ ..] if *c < 0x80 => (low(a) | (low(b) << 7) | (low(c) << 14), rest),
        [a, b, c, d, rest @ ..] if *d < 0x80 => (
            low(a) | (low(b) << 7) | (low(c) << 14) | (low(d) << 21),
            rest,
        ),
        _ => return decode_many_groups(input, u64::BITS),
    };
    *input = rest;
    Ok(value)
}

pub struct VarBytes {
    bytes: [u8; 8],
    len: usize,
}

impl VarBytes {
    #[inline]
    pub fn word(&self) -> u64 {
        u64::from_le_bytes(self.bytes)
    }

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

    pub const fn to_bytes(self) -> VarBytes {
        let value = self.0.cast_unsigned() as u64;
        let (bytes, len) = match value {
            0..0x80 => (value.to_le_bytes(), 1),
            0x80..0x4000 => (mark(spread_five(value), 2), 2),
            0x4000..0x20_0000 => (mark(spread_five(value), 3), 3),
            _ => {
                let len = group_count(value);
                (mark(spread_five(value), len), len)
            }
        };
        VarBytes { bytes, len }
    }

    #[inline]
    pub(crate) fn put(self, out: &mut impl Sink) {
        let value = u64::from(self.0.cast_unsigned());
        if !put_short(value, out) {
            put_three_to_five(value, out);
        }
    }
}

impl Encode for VarInt {
    #[inline]
    fn encode(&self, out: &mut impl Sink) -> Result<()> {
        self.put(out);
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
    #[inline]
    pub(crate) fn put(self, out: &mut impl Sink) {
        let value = self.0.cast_unsigned();
        if put_short(value, out) {
            return;
        }
        if value < 1 << 21 {
            out.put(&[
                value as u8 | 0x80,
                (value >> 7) as u8 | 0x80,
                (value >> 14) as u8,
            ]);
        } else if value < 1 << 28 {
            out.put(&[
                value as u8 | 0x80,
                (value >> 7) as u8 | 0x80,
                (value >> 14) as u8 | 0x80,
                (value >> 21) as u8,
            ]);
        } else if value < 1 << 35 {
            out.put(&[
                value as u8 | 0x80,
                (value >> 7) as u8 | 0x80,
                (value >> 14) as u8 | 0x80,
                (value >> 21) as u8 | 0x80,
                (value >> 28) as u8,
            ]);
        } else {
            put_three_to_ten(value, out);
        }
    }
}

impl Encode for VarLong {
    #[inline]
    fn encode(&self, out: &mut impl Sink) -> Result<()> {
        self.put(out);
        Ok(())
    }
}

impl Decode<'_> for VarLong {
    #[inline]
    fn decode(input: &mut &[u8]) -> Result<Self> {
        decode_long_groups(input).map(|value| Self(value.cast_signed()))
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
