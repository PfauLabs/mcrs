use alloc::borrow::Cow;
use alloc::string::String;
use core::fmt;
use core::ops::Deref;

use crate::error::{MalformedString, ReadError};
use crate::payload::take_string;

const HIGH: u64 = 0x8080_8080_8080_8080;
const LONG_TEXT: usize = 64;

#[inline(always)]
pub(crate) fn ascii_str(bytes: &[u8]) -> Option<&str> {
    if ascii(bytes) {
        // SAFETY: ascii returned true for this slice, and each ASCII byte is valid UTF-8.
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

    #[inline(always)]
    pub fn read(input: &mut &'a [u8]) -> Result<Self, ReadError> {
        take_string(input).map(Self).ok_or(ReadError::UnexpectedEnd)
    }

    #[inline]
    pub fn as_bytes(self) -> &'a [u8] {
        self.0
    }

    #[inline(always)]
    pub fn to_str(self) -> Result<Cow<'a, str>, MalformedString> {
        match ascii_str(self.0) {
            Some(text) => Ok(Cow::Borrowed(text)),
            None => non_ascii(self.0),
        }
    }

    #[inline]
    pub fn decode_into(self, text: &mut String) -> Result<(), MalformedString> {
        match ascii_str(self.0) {
            Some(ascii) => {
                text.push_str(ascii);
                Ok(())
            }
            None => append_non_ascii(self.0, text),
        }
    }
}

impl PartialEq<str> for StrRef<'_> {
    #[inline]
    fn eq(&self, other: &str) -> bool {
        if self.0.len() < other.len() {
            return false;
        }
        if self.0.len() == other.len() && same_length_equal(self.0, other.as_bytes()) {
            return !has_four_byte_lead(self.0);
        }
        !ascii(self.0) && decodes_to(self.0, other)
    }
}

#[inline]
fn same_length_equal(left: &[u8], right: &[u8]) -> bool {
    match (short_words(left), short_words(right)) {
        (Some(left), Some(right)) => left == right,
        _ => left == right,
    }
}

fn non_ascii(bytes: &[u8]) -> Result<Cow<'_, str>, MalformedString> {
    let run = first_plain_run(bytes)?;
    if run.len() == bytes.len() {
        return Ok(Cow::Borrowed(run));
    }
    let mut text = String::with_capacity(bytes.len());
    append_runs(bytes, run, &mut text)?;
    Ok(Cow::Owned(text))
}

fn append_non_ascii(bytes: &[u8], text: &mut String) -> Result<(), MalformedString> {
    let run = first_plain_run(bytes)?;
    let mut rest = bytes.get(run.len()..).unwrap_or_default();
    while !rest.is_empty() {
        character(&mut rest)?;
    }
    append_runs(bytes, run, text)
}

#[inline]
fn first_plain_run(bytes: &[u8]) -> Result<&str, MalformedString> {
    if has_four_byte_lead(bytes) {
        return Err(MalformedString);
    }
    if bytes.len() > LONG_TEXT
        && let Ok(text) = core::str::from_utf8(bytes)
    {
        return Ok(text);
    }
    Ok(first_run(bytes))
}

#[inline]
fn append_runs<'a>(
    mut rest: &'a [u8],
    mut run: &'a str,
    text: &mut String,
) -> Result<(), MalformedString> {
    loop {
        text.push_str(run);
        rest = rest.get(run.len()..).unwrap_or_default();
        if rest.is_empty() {
            return Ok(());
        }
        loop {
            text.push(character(&mut rest)?);
            if !matches!(rest.first(), Some(0xC0 | 0xED)) {
                break;
            }
        }
        run = first_run(rest);
    }
}

#[inline]
fn first_run(bytes: &[u8]) -> &str {
    match bytes.utf8_chunks().next() {
        Some(chunk) => chunk.valid(),
        None => "",
    }
}

#[inline]
fn has_four_byte_lead(bytes: &[u8]) -> bool {
    let lead = |word: u64| ((word & !HIGH) + (HIGH >> 3)) & word;
    let (words, tail) = bytes.as_chunks::<8>();
    let found = match bytes.last_chunk::<8>() {
        Some(last) => words
            .iter()
            .fold(lead(u64::from_ne_bytes(*last)), |found, word| {
                found | lead(u64::from_ne_bytes(*word))
            }),
        None => tail
            .iter()
            .fold(0, |found, &byte| found | lead(byte.into())),
    };
    found & HIGH != 0
}

fn decodes_to(mut bytes: &[u8], other: &str) -> bool {
    let mut expected = other.chars();
    while !bytes.is_empty() {
        match character(&mut bytes) {
            Ok(character) if expected.next() == Some(character) => {}
            _ => return false,
        }
    }
    expected.next().is_none()
}

#[inline]
fn character(rest: &mut &[u8]) -> Result<char, MalformedString> {
    let point = match *rest {
        &[
            0xED,
            a @ 0xA0..=0xAF,
            b @ 0x80..=0xBF,
            0xED,
            c @ 0xB0..=0xBF,
            d @ 0x80..=0xBF,
            ref tail @ ..,
        ] => {
            *rest = tail;
            let bits = |byte: u8, mask: u8| u32::from(byte & mask);
            let high = (bits(a, 0x0F) << 6) | bits(b, 0x3F);
            let low = (bits(c, 0x0F) << 6) | bits(d, 0x3F);
            0x1_0000 + (high << 10) + low
        }
        _ => code_unit(rest)?.into(),
    };
    Ok(char::from_u32(point).unwrap_or(char::REPLACEMENT_CHARACTER))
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

#[inline(always)]
fn ascii(bytes: &[u8]) -> bool {
    if let (Some(&head), Some(&tail)) = (bytes.first_chunk(), bytes.last_chunk()) {
        return if bytes.len() <= 16 {
            (u64::from_ne_bytes(head) | u64::from_ne_bytes(tail)) & HIGH == 0
        } else {
            long_ascii(bytes)
        };
    }
    if let (Some(&head), Some(&tail)) = (bytes.first_chunk(), bytes.last_chunk()) {
        return (u32::from_ne_bytes(head) | u32::from_ne_bytes(tail)) & HIGH as u32 == 0;
    }
    match (bytes.first(), bytes.get(bytes.len() / 2), bytes.last()) {
        (Some(first), Some(middle), Some(last)) => (first | middle | last).is_ascii(),
        _ => true,
    }
}

#[inline(always)]
fn long_ascii(bytes: &[u8]) -> bool {
    match (bytes.first_chunk(), bytes.last_chunk()) {
        (Some(&head), Some(&tail)) if bytes.len() <= 32 => {
            (u128::from_ne_bytes(head) | u128::from_ne_bytes(tail))
                & u128::from_ne_bytes([0x80; 16])
                == 0
        }
        _ => bytes.first().is_some_and(u8::is_ascii) && ascii_over_32(bytes),
    }
}

#[inline(never)]
fn ascii_over_32(bytes: &[u8]) -> bool {
    bytes.is_ascii()
}

#[inline(always)]
fn short_words(bytes: &[u8]) -> Option<[u64; 2]> {
    let half = |half: [u8; 4]| u64::from(u32::from_ne_bytes(half));
    match (bytes.first_chunk(), bytes.last_chunk()) {
        (Some(&head), Some(&tail)) if bytes.len() <= 16 => {
            return Some([u64::from_ne_bytes(head), u64::from_ne_bytes(tail)]);
        }
        (Some(_), _) => return None,
        _ => {}
    }
    if let (Some(&head), Some(&tail)) = (bytes.first_chunk(), bytes.last_chunk()) {
        return Some([half(head), half(tail)]);
    }
    let middle = bytes.get(bytes.len() / 2).copied().unwrap_or_default();
    let first = bytes.first().copied().unwrap_or_default();
    let last = bytes.last().copied().unwrap_or_default();
    Some([half([first, middle, last, 0]), 0])
}

#[derive(Clone, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TagString(String);

impl TagString {
    #[inline]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl Deref for TagString {
    type Target = str;

    #[inline]
    fn deref(&self) -> &str {
        &self.0
    }
}

impl AsRef<str> for TagString {
    #[inline]
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl From<&str> for TagString {
    fn from(text: &str) -> Self {
        Self(text.into())
    }
}

impl From<&String> for TagString {
    fn from(text: &String) -> Self {
        Self(text.clone())
    }
}

impl From<&TagString> for TagString {
    fn from(text: &TagString) -> Self {
        text.clone()
    }
}

impl From<String> for TagString {
    fn from(text: String) -> Self {
        Self(text)
    }
}

impl From<TagString> for String {
    fn from(text: TagString) -> Self {
        text.0
    }
}

impl PartialEq<str> for TagString {
    #[inline]
    fn eq(&self, other: &str) -> bool {
        self.0 == *other
    }
}

impl PartialEq<String> for TagString {
    #[inline]
    fn eq(&self, other: &String) -> bool {
        self.0 == *other
    }
}

impl PartialEq<&str> for TagString {
    #[inline]
    fn eq(&self, other: &&str) -> bool {
        self.0 == **other
    }
}

impl fmt::Debug for TagString {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&self.0, formatter)
    }
}

impl fmt::Display for TagString {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.0, formatter)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct TextRef<'t>(&'t str);

impl<'t> TextRef<'t> {
    #[inline]
    pub fn as_str(self) -> Cow<'t, str> {
        Cow::Borrowed(self.0)
    }

    #[inline]
    pub fn is_empty(self) -> bool {
        self.0.is_empty()
    }
}

impl<'t> From<&'t TagString> for TextRef<'t> {
    #[inline]
    fn from(text: &'t TagString) -> Self {
        Self(&text.0)
    }
}

impl From<TextRef<'_>> for TagString {
    fn from(text: TextRef<'_>) -> Self {
        Self(text.0.into())
    }
}

impl PartialEq<str> for TextRef<'_> {
    #[inline]
    fn eq(&self, other: &str) -> bool {
        self.0 == other
    }
}

impl PartialEq<&str> for TextRef<'_> {
    #[inline]
    fn eq(&self, other: &&str) -> bool {
        self.0 == *other
    }
}

impl fmt::Debug for TextRef<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self.0, formatter)
    }
}

impl fmt::Display for TextRef<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self.0, formatter)
    }
}

impl serde::Serialize for TagString {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.0)
    }
}
