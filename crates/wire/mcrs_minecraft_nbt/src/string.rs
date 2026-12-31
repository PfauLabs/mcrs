use alloc::borrow::Cow;
use alloc::string::String;

use crate::error::MalformedString;

#[inline]
pub(crate) fn ascii_str(bytes: &[u8]) -> Option<&str> {
    if bytes.is_ascii() {
        // SAFETY: is_ascii returned true for this slice, and each ASCII byte is valid UTF-8.
        Some(unsafe { core::str::from_utf8_unchecked(bytes) })
    } else {
        None
    }
}

#[derive(Clone, Copy, Debug)]
pub struct StrRef<'a>(&'a [u8]);

impl<'a> StrRef<'a> {
    #[inline]
    pub(crate) fn new(bytes: &'a [u8]) -> Self {
        Self(bytes)
    }

    #[inline]
    pub fn as_bytes(self) -> &'a [u8] {
        self.0
    }

    #[inline]
    pub fn to_str(self) -> Result<Cow<'a, str>, MalformedString> {
        match ascii_str(self.0) {
            Some(text) => Ok(Cow::Borrowed(text)),
            None => non_ascii(self.0),
        }
    }
}

impl PartialEq<str> for StrRef<'_> {
    #[inline]
    fn eq(&self, other: &str) -> bool {
        if self.0 == other.as_bytes() {
            return has_no_four_byte_lead(self.0);
        }
        if self.0.is_ascii() && other.is_ascii() {
            return false;
        }
        decodes_to(self.0, other)
    }
}

#[inline]
fn has_no_four_byte_lead(bytes: &[u8]) -> bool {
    bytes.iter().all(|&byte| byte < 0xF0)
}

#[cold]
fn non_ascii(bytes: &[u8]) -> Result<Cow<'_, str>, MalformedString> {
    if has_no_four_byte_lead(bytes)
        && let Ok(text) = core::str::from_utf8(bytes)
    {
        return Ok(Cow::Borrowed(text));
    }
    decode(bytes).map(Cow::Owned)
}

fn decode(bytes: &[u8]) -> Result<String, MalformedString> {
    let mut text = String::with_capacity(bytes.len());
    for character in (Characters { rest: bytes }) {
        text.push(character?);
    }
    Ok(text)
}

fn decodes_to(bytes: &[u8], other: &str) -> bool {
    let mut expected = other.chars();
    for character in (Characters { rest: bytes }) {
        match character {
            Ok(character) if expected.next() == Some(character) => {}
            _ => return false,
        }
    }
    expected.next().is_none()
}

struct Characters<'a> {
    rest: &'a [u8],
}

impl Iterator for Characters<'_> {
    type Item = Result<char, MalformedString>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.rest.is_empty() {
            return None;
        }
        Some(self.character())
    }
}

impl Characters<'_> {
    fn character(&mut self) -> Result<char, MalformedString> {
        let unit = code_unit(&mut self.rest)?;
        if (0xD800..0xDC00).contains(&unit) && !self.rest.is_empty() {
            let mut after = self.rest;
            let low = code_unit(&mut after)?;
            if (0xDC00..0xE000).contains(&low) {
                self.rest = after;
                let point = 0x1_0000 + ((u32::from(unit) - 0xD800) << 10) + u32::from(low) - 0xDC00;
                return Ok(char::from_u32(point).unwrap_or(char::REPLACEMENT_CHARACTER));
            }
        }
        Ok(char::from_u32(unit.into()).unwrap_or(char::REPLACEMENT_CHARACTER))
    }
}

fn code_unit(rest: &mut &[u8]) -> Result<u16, MalformedString> {
    let (&first, tail) = rest.split_first().ok_or(MalformedString)?;
    *rest = tail;
    match first {
        0x00..=0x7F => Ok(first.into()),
        0xC0..=0xDF => Ok((u16::from(first & 0x1F) << 6) | continuation(rest)?),
        0xE0..=0xEF => {
            let high = u16::from(first & 0x0F) << 12;
            let middle = continuation(rest)? << 6;
            Ok(high | middle | continuation(rest)?)
        }
        _ => Err(MalformedString),
    }
}

fn continuation(rest: &mut &[u8]) -> Result<u16, MalformedString> {
    let (&byte, tail) = rest.split_first().ok_or(MalformedString)?;
    *rest = tail;
    if byte & 0xC0 == 0x80 {
        Ok(u16::from(byte & 0x3F))
    } else {
        Err(MalformedString)
    }
}
