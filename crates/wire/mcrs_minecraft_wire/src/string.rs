use crate::input::{MAX_TEXT_UNITS, decode_text, encode_text};
use crate::{Decode, DecodeWithin, Encode, EncodeWithin, Result, Sink};
use alloc::borrow::ToOwned;
use alloc::boxed::Box;
use alloc::string::String;

impl EncodeWithin for str {
    #[inline]
    fn encode_within(&self, max: usize, out: &mut impl Sink) -> Result<()> {
        encode_text(self, max, out)
    }
}

impl Encode for str {
    #[inline]
    fn encode(&self, out: &mut impl Sink) -> Result<()> {
        self.encode_within(MAX_TEXT_UNITS, out)
    }
}

impl EncodeWithin for String {
    #[inline]
    fn encode_within(&self, max: usize, out: &mut impl Sink) -> Result<()> {
        self.as_str().encode_within(max, out)
    }
}

impl Encode for String {
    #[inline]
    fn encode(&self, out: &mut impl Sink) -> Result<()> {
        self.as_str().encode(out)
    }
}

impl<'a> DecodeWithin<'a> for &'a str {
    #[inline]
    fn decode_within(max: usize, input: &mut &'a [u8]) -> Result<Self> {
        decode_text(input, max)
    }
}

impl<'a> Decode<'a> for &'a str {
    #[inline]
    fn decode(input: &mut &'a [u8]) -> Result<Self> {
        decode_text(input, MAX_TEXT_UNITS)
    }
}

impl<'a> DecodeWithin<'a> for String {
    #[inline]
    fn decode_within(max: usize, input: &mut &'a [u8]) -> Result<Self> {
        decode_text(input, max).map(str::to_owned)
    }
}

impl Decode<'_> for String {
    #[inline]
    fn decode(input: &mut &[u8]) -> Result<Self> {
        Self::decode_within(MAX_TEXT_UNITS, input)
    }
}

impl<'a> DecodeWithin<'a> for Box<str> {
    #[inline]
    fn decode_within(max: usize, input: &mut &'a [u8]) -> Result<Self> {
        decode_text(input, max).map(Box::from)
    }
}

impl Decode<'_> for Box<str> {
    #[inline]
    fn decode(input: &mut &[u8]) -> Result<Self> {
        Self::decode_within(MAX_TEXT_UNITS, input)
    }
}

pub fn utf16_len(text: &str) -> usize {
    text.encode_utf16().count()
}

pub fn utf16_position(text: &str, offset: usize) -> usize {
    text.get(..text.floor_char_boundary(offset))
        .map_or(0, utf16_len)
}

pub fn utf16_byte_offset(text: &str, position: usize) -> usize {
    let mut units = 0;
    for (offset, c) in text.char_indices() {
        if units >= position {
            return offset;
        }
        units += c.len_utf16();
    }
    text.len()
}

pub enum Hex {}

impl Hex {
    #[inline]
    #[must_use]
    pub const fn digit(byte: u8) -> Option<u8> {
        match byte {
            b'0'..=b'9' => Some(byte - b'0'),
            b'a'..=b'f' => Some(byte - b'a' + 10),
            b'A'..=b'F' => Some(byte - b'A' + 10),
            _ => None,
        }
    }

    #[must_use]
    pub fn parse_u32(text: &str) -> Option<u32> {
        if text.is_empty() {
            return None;
        }
        text.bytes().try_fold(0u32, |value, byte| {
            value
                .checked_mul(16)?
                .checked_add(u32::from(Self::digit(byte)?))
        })
    }
}
