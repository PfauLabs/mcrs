use crate::{Decode, Encode, Error, ErrorKind, Result, Sink, VarInt};

pub const MAX_NESTING: u32 = 64;

pub(crate) const MAX_TEXT_UNITS: usize = 32767;

#[inline]
pub(crate) fn take<'a>(input: &mut &'a [u8], len: usize) -> Result<&'a [u8]> {
    let (head, rest) = input.split_at_checked(len).ok_or_else(unexpected_end)?;
    *input = rest;
    Ok(head)
}

#[inline]
pub(crate) fn take_array<'a, const N: usize>(input: &mut &'a [u8]) -> Result<&'a [u8; N]> {
    let (head, rest) = input.split_first_chunk().ok_or_else(unexpected_end)?;
    *input = rest;
    Ok(head)
}

fn unexpected_end() -> Error {
    ErrorKind::UnexpectedEnd.into()
}

#[inline]
pub(crate) fn check_limit(len: usize, max: usize) -> Result<()> {
    if len > max {
        Err(ErrorKind::TooLong { len, max }.into())
    } else {
        Ok(())
    }
}

#[inline]
pub fn decode_count(input: &mut &[u8], max: usize) -> Result<usize> {
    let VarInt(count) = VarInt::decode(input)?;
    let count =
        usize::try_from(count).map_err(|_| Error::from(ErrorKind::NegativeLength(count)))?;
    check_limit(count, max)?;
    if count > input.len() {
        return Err(unexpected_end());
    }
    Ok(count)
}

#[inline]
pub fn encode_count(len: usize, max: usize, out: &mut impl Sink) -> Result<()> {
    check_limit(len, max)?;
    let count = i32::try_from(len).map_err(|_| {
        Error::from(ErrorKind::TooLong {
            len,
            max: i32::MAX as usize,
        })
    })?;
    VarInt(count).encode(out)
}

pub(crate) fn decode_text<'a>(input: &mut &'a [u8], max_units: usize) -> Result<&'a str> {
    let len = decode_count(input, max_units.saturating_mul(3))?;
    let text =
        str::from_utf8(take(input, len)?).map_err(|_| Error::from(ErrorKind::InvalidUtf8))?;
    check_units(text, max_units)?;
    Ok(text)
}

#[inline]
pub(crate) fn encode_text(text: &str, max_units: usize, out: &mut impl Sink) -> Result<()> {
    check_units(text, max_units)?;
    encode_count(text.len(), usize::MAX, out)?;
    out.put(text.as_bytes());
    Ok(())
}

#[inline]
fn check_units(text: &str, max: usize) -> Result<()> {
    if text.len() <= max {
        return Ok(());
    }
    check_limit(text.encode_utf16().count(), max)
}
