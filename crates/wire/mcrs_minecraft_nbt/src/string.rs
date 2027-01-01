use alloc::borrow::Cow;
use alloc::boxed::Box;
use alloc::string::String;
use core::cmp::Ordering;
use core::fmt;
use core::hash::{Hash, Hasher};
use core::ops::Deref;

use crate::error::{MalformedString, ReadError, WriteError};
use crate::payload::take_string;
use crate::wire::Output;

const HIGH: u64 = 0x8080_8080_8080_8080;
const ONES: u64 = 0x0101_0101_0101_0101;
const LONG_TEXT: usize = 64;
const ALWAYS_WRITABLE: usize = u16::MAX as usize / 2;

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

    #[cold]
    #[inline(never)]
    fn to_checked_str(self) -> Cow<'a, str> {
        match self.to_str() {
            Ok(text) => text,
            Err(MalformedString) => String::from_utf8_lossy(self.0),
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
        check_written_length(bytes, run)?;
        return Ok(Cow::Borrowed(run));
    }
    let mut text = String::with_capacity(bytes.len());
    append_runs(bytes, run, &mut text)?;
    check_written_length(bytes, &text)?;
    Ok(Cow::Owned(text))
}

fn append_non_ascii(bytes: &[u8], text: &mut String) -> Result<(), MalformedString> {
    if bytes.len() > ALWAYS_WRITABLE {
        text.push_str(&non_ascii(bytes)?);
        return Ok(());
    }
    let run = first_plain_run(bytes)?;
    let mut rest = bytes.get(run.len()..).unwrap_or_default();
    while !rest.is_empty() {
        character(&mut rest)?;
    }
    append_runs(bytes, run, text)
}

fn check_written_length(bytes: &[u8], text: &str) -> Result<(), MalformedString> {
    if bytes.len() > ALWAYS_WRITABLE && modified_length(text) > u16::MAX.into() {
        return Err(MalformedString);
    }
    Ok(())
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
pub(crate) fn code_units(mut bytes: &[u8]) -> Result<u64, MalformedString> {
    if ascii(bytes) {
        return Ok(bytes.len() as u64);
    }
    let mut units = 0;
    while !bytes.is_empty() {
        code_unit(&mut bytes)?;
        units += 1;
    }
    Ok(units)
}

pub(crate) fn is_malformed(bytes: &[u8]) -> bool {
    !ascii(bytes) && code_units(bytes).is_err()
}

#[inline]
pub(crate) fn same_text(left: &[u8], right: &[u8]) -> bool {
    left == right
        || !(ascii(left) && ascii(right))
            && !is_malformed(left)
            && !is_malformed(right)
            && text_order(left, right).is_eq()
}

pub(crate) fn text_order(mut left: &[u8], mut right: &[u8]) -> Ordering {
    let differing = left.iter().zip(right).find(|(left, right)| left != right);
    match differing {
        None => return left.len().cmp(&right.len()),
        Some((left, right)) if left.is_ascii() && right.is_ascii() => return left.cmp(right),
        Some(_) => {}
    }
    while !left.is_empty() && !right.is_empty() {
        match (character(&mut left), character(&mut right)) {
            (Ok(left), Ok(right)) if left == right => {}
            (Ok(left), Ok(right)) => return left.cmp(&right),
            _ => break,
        }
    }
    left.len().cmp(&right.len())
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
pub(crate) fn glance(b: &[u8]) -> (u64, u64) {
    let bad = |x: u64| (x | x.wrapping_sub(ONES)) & HIGH;
    if let (Some(a), Some(z)) = (b.first_chunk::<8>(), b.last_chunk::<8>()) {
        let (a, z) = (u64::from_le_bytes(*a), u64::from_le_bytes(*z));
        let mut found = bad(a) | bad(z);
        if b.len() > 16 {
            for w in b.as_chunks::<8>().0 {
                found |= bad(u64::from_le_bytes(*w));
            }
        }
        (found, a ^ z.rotate_left(29))
    } else if let (Some(a), Some(z)) = (b.first_chunk::<4>(), b.last_chunk::<4>()) {
        let x = u64::from(u32::from_le_bytes(*a)) | (u64::from(u32::from_le_bytes(*z)) << 32);
        (bad(x), x)
    } else if let (Some(&a), Some(&z), Some(&m)) = (b.first(), b.last(), b.get(b.len() / 2)) {
        let x = u64::from(a) | (u64::from(m) << 8) | (u64::from(z) << 16);
        (bad(x | (ONES << 24)), x)
    } else {
        (0, 0)
    }
}

#[inline(always)]
pub(crate) fn is_rare(text: &[u8]) -> bool {
    let (rare, _) = glance(text);
    rare != 0
}

#[inline(always)]
pub(crate) fn ascii(bytes: &[u8]) -> bool {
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
    bytes.len() <= ALWAYS_WRITABLE && bytes.is_ascii()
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

macro_rules! sizes {
    ($($plain:ident)*; $first:ident $($rare:ident)*) => {
        #[derive(Clone, Copy)]
        #[repr(u8)]
        pub(crate) enum Size {
            $($plain,)*
            $first = 32,
            $($rare,)*
        }

        static SIZES: [[Size; 24]; 2] = [
            [$(Size::$plain),*],
            [Size::$first, $(Size::$rare),*],
        ];
    };
}

sizes! {
    P0 P1 P2 P3 P4 P5 P6 P7 P8 P9 P10 P11 P12 P13 P14 P15 P16 P17 P18 P19 P20 P21 P22 P23;
    R0 R1 R2 R3 R4 R5 R6 R7 R8 R9 R10 R11 R12 R13 R14 R15 R16 R17 R18 R19 R20 R21 R22 R23
}

impl Size {
    #[inline(always)]
    fn of(length: usize, plain: bool) -> Self {
        let [good, rare] = &SIZES;
        *(if plain { good } else { rare })
            .get(length)
            .unwrap_or(&Self::P0)
    }

    #[inline(always)]
    fn of_plain(length: usize) -> Self {
        let [good, _] = &SIZES;
        *good.get(length).unwrap_or(&Self::P0)
    }

    #[inline(always)]
    pub(crate) fn len(self) -> usize {
        self as usize & 31
    }

    #[inline(always)]
    pub(crate) fn plain(self) -> bool {
        (self as u8) < 32
    }
}

pub(crate) const SHORT_TEXT: usize = 23;

#[derive(Clone)]
pub(crate) enum Text {
    Short(Size, [u8; SHORT_TEXT]),
    Long(Box<str>),
}

pub(crate) const NO_TEXT: TagString = TagString(Text::Short(Size::P0, [0; SHORT_TEXT]));

#[inline(always)]
pub(crate) fn words(b: &[u8]) -> [u64; 3] {
    let n = b.len();
    let tail = b.last_chunk::<8>().map_or(0, |b| u64::from_le_bytes(*b));
    let last = |used: usize| {
        if used == 0 {
            ONES
        } else {
            (tail >> (64 - 8 * used)) | ONES.unbounded_shl(8 * used as u32)
        }
    };
    if let Some(first) = b.first_chunk::<8>() {
        let first = u64::from_le_bytes(*first);
        return match b.get(8..16).and_then(|b| b.first_chunk::<8>()) {
            Some(middle) => [first, u64::from_le_bytes(*middle), last(n - 16)],
            None => [first, last(n - 8), ONES],
        };
    }
    let short = if let (Some(a), Some(z)) = (b.first_chunk::<4>(), b.last_chunk::<4>()) {
        u64::from(u32::from_le_bytes(*a)) | (u64::from(u32::from_le_bytes(*z)) << (8 * (n - 4)))
    } else if let (Some(a), Some(m), Some(z)) = (b.first(), b.get(n / 2), b.last()) {
        u64::from(*a) | (u64::from(*m) << (8 * (n / 2))) | (u64::from(*z) << (8 * (n - 1)))
    } else {
        0
    };
    [short | (ONES << (8 * n)), ONES, ONES]
}

#[inline(always)]
fn plain_words(w: [u64; 3]) -> bool {
    let bad = |x: u64| x | x.wrapping_sub(ONES);
    let [x, y, z] = w;
    (bad(x) | bad(y) | bad(z)) & HIGH == 0
}

#[inline(always)]
pub(crate) fn stored(a: &[u8; SHORT_TEXT]) -> [u64; 3] {
    let word = |b: Option<&[u8; 8]>| b.map_or(0, |b| u64::from_le_bytes(*b));
    [
        word(a.first_chunk()),
        word(a.get(8..16).and_then(|b| b.first_chunk())),
        word(a.last_chunk()) >> 8,
    ]
}

static MASKS: [[u64; 3]; SHORT_TEXT + 1] = {
    let mut masks = [[0; 3]; SHORT_TEXT + 1];
    let mut length = 0;
    let mut rest: &mut [[u64; 3]] = &mut masks;
    while let [first, tail @ ..] = rest {
        *first = [mask(length, 0), mask(length, 8), mask(length, 16)];
        length += 1;
        rest = tail;
    }
    masks
};

const fn mask(length: usize, before: usize) -> u64 {
    match length.saturating_sub(before) {
        0 => 0,
        bytes @ 1..8 => (1 << (8 * bytes)) - 1,
        _ => u64::MAX,
    }
}

#[inline(always)]
pub(crate) fn short_place(key: &[u8]) -> Option<impl Fn(&TagString) -> bool> {
    let [x, y, z] = words(key);
    let &[l, m, n] = MASKS.get(key.len())?;
    let length = key.len();
    Some(move |held: &TagString| match &held.0 {
        Text::Short(size, bytes) if size.len() == length => {
            let [p, q, r] = stored(bytes);
            ((p ^ x) & l) | ((q ^ y) & m) | ((r ^ z) & n) == 0
        }
        _ => false,
    })
}

#[inline(always)]
fn put_words(a: &mut [u8; SHORT_TEXT], [x, y, z]: [u64; 3]) {
    if let Some(to) = a.last_chunk_mut::<8>() {
        *to = ((y >> 56) | (z << 8)).to_le_bytes();
    }
    if let Some(to) = a.get_mut(8..16).and_then(|b| b.first_chunk_mut::<8>()) {
        *to = y.to_le_bytes();
    }
    if let Some(to) = a.first_chunk_mut::<8>() {
        *to = x.to_le_bytes();
    }
}

#[inline(always)]
pub(crate) fn set_text(to: &mut TagString, payload: &[u8], at: usize, n: usize, plain: bool) {
    if let (Text::Short(size, to), Some(a), true) = (
        &mut to.0,
        payload
            .get(at..at + SHORT_TEXT)
            .and_then(|b| b.first_chunk::<SHORT_TEXT>()),
        n <= SHORT_TEXT && plain,
    ) {
        if let (Some(to), Some(a)) = (to.last_chunk_mut::<8>(), a.last_chunk::<8>()) {
            *to = *a;
        }
        if let (Some(to), Some(a)) = (to.first_chunk_mut::<16>(), a.first_chunk::<16>()) {
            *to = *a;
        }
        *size = Size::of_plain(n);
        return;
    }
    *to = far_text(payload, at, n);
}

#[inline(never)]
fn far_text(payload: &[u8], at: usize, n: usize) -> TagString {
    TagString::wire(payload.get(at..at + n).unwrap_or_default())
}

#[derive(Clone)]
pub struct TagString(pub(crate) Text);

impl TagString {
    #[inline(always)]
    fn new(text: &str) -> Self {
        if text.len() > SHORT_TEXT {
            return Self(Text::Long(text.into()));
        }
        let mut short = NO_TEXT;
        short.set_short(text.as_bytes());
        short
    }

    #[inline(always)]
    pub(crate) fn set_short(&mut self, text: &[u8]) {
        if let Text::Short(size, a) = &mut self.0 {
            let w = words(text);
            put_words(a, w);
            *size = Size::of(text.len(), plain_words(w));
        }
    }

    #[inline(always)]
    pub(crate) fn wire(bytes: &[u8]) -> Self {
        match ascii_str(bytes) {
            Some(text) => Self::new(text),
            None => Self::new(&StrRef::new(bytes).to_checked_str()),
        }
    }

    #[inline(always)]
    pub(crate) fn bytes(&self) -> &[u8] {
        match &self.0 {
            Text::Short(size, a) => a.get(..size.len()).unwrap_or_default(),
            Text::Long(text) => text.as_bytes(),
        }
    }

    #[inline]
    pub fn as_str(&self) -> &str {
        match &self.0 {
            Text::Short(..) => ascii_str(self.bytes())
                .unwrap_or_else(|| core::str::from_utf8(self.bytes()).unwrap_or_default()),
            Text::Long(text) => text,
        }
    }

    pub(crate) fn heap_bytes(&self) -> usize {
        match &self.0 {
            Text::Short(..) => 0,
            Text::Long(text) => text.len(),
        }
    }
}

impl Default for TagString {
    fn default() -> Self {
        NO_TEXT
    }
}

impl Deref for TagString {
    type Target = str;

    #[inline]
    fn deref(&self) -> &str {
        self.as_str()
    }
}

impl AsRef<str> for TagString {
    #[inline]
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

impl From<&str> for TagString {
    #[inline]
    fn from(text: &str) -> Self {
        Self::new(text)
    }
}

impl From<&String> for TagString {
    fn from(text: &String) -> Self {
        Self::new(text)
    }
}

impl From<&TagString> for TagString {
    fn from(text: &TagString) -> Self {
        text.clone()
    }
}

impl From<String> for TagString {
    fn from(text: String) -> Self {
        if text.len() > SHORT_TEXT {
            Self(Text::Long(text.into_boxed_str()))
        } else {
            Self::new(&text)
        }
    }
}

impl From<TagString> for String {
    fn from(text: TagString) -> Self {
        match text.0 {
            Text::Long(text) => text.into_string(),
            Text::Short(..) => text.as_str().into(),
        }
    }
}

impl PartialEq for TagString {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.bytes() == other.bytes()
    }
}

impl Eq for TagString {}

impl PartialOrd for TagString {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for TagString {
    fn cmp(&self, other: &Self) -> Ordering {
        self.bytes().cmp(other.bytes())
    }
}

impl Hash for TagString {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.bytes().hash(state);
    }
}

impl PartialEq<str> for TagString {
    #[inline]
    fn eq(&self, other: &str) -> bool {
        self.bytes() == other.as_bytes()
    }
}

impl PartialEq<String> for TagString {
    #[inline]
    fn eq(&self, other: &String) -> bool {
        *self == **other
    }
}

impl PartialEq<&str> for TagString {
    #[inline]
    fn eq(&self, other: &&str) -> bool {
        *self == **other
    }
}

impl fmt::Debug for TagString {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self.as_str(), formatter)
    }
}

impl fmt::Display for TagString {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self.as_str(), formatter)
    }
}

#[derive(Clone, Copy)]
pub struct TextRef<'t>(TextForm<'t>);

#[derive(Clone, Copy)]
enum TextForm<'t> {
    Wire(&'t [u8]),
    Utf8(&'t [u8]),
}

impl<'t> TextRef<'t> {
    #[inline(always)]
    pub(crate) fn wire(bytes: &'t [u8]) -> Self {
        Self(TextForm::Wire(bytes))
    }

    #[inline(always)]
    fn bytes(self) -> &'t [u8] {
        match self.0 {
            TextForm::Wire(bytes) | TextForm::Utf8(bytes) => bytes,
        }
    }

    #[inline]
    fn is_wire(self) -> bool {
        matches!(self.0, TextForm::Wire(_))
    }

    #[inline]
    pub fn as_str(self) -> Cow<'t, str> {
        match ascii_str(self.bytes()) {
            Some(text) => text.into(),
            None if self.is_wire() => StrRef::new(self.bytes()).to_checked_str(),
            None => String::from_utf8_lossy(self.bytes()),
        }
    }

    #[inline]
    pub fn is_empty(self) -> bool {
        self.bytes().is_empty()
    }

    #[inline]
    pub(crate) fn utf8(self) -> Cow<'t, [u8]> {
        if !self.is_wire() || !is_rare(self.bytes()) {
            return self.bytes().into();
        }
        match StrRef::new(self.bytes()).to_checked_str() {
            Cow::Borrowed(text) => text.as_bytes().into(),
            Cow::Owned(text) => text.into_bytes().into(),
        }
    }
}

impl<'t> From<&'t TagString> for TextRef<'t> {
    #[inline]
    fn from(text: &'t TagString) -> Self {
        Self(TextForm::Utf8(text.bytes()))
    }
}

impl From<TextRef<'_>> for TagString {
    fn from(text: TextRef<'_>) -> Self {
        Self::new(&text.as_str())
    }
}

impl PartialEq for TextRef<'_> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.bytes() == other.bytes()
            || (self.is_wire() != other.is_wire() && self.utf8() == other.utf8())
    }
}

impl Eq for TextRef<'_> {}

impl Hash for TextRef<'_> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.utf8().hash(state);
    }
}

impl PartialEq<str> for TextRef<'_> {
    #[inline]
    fn eq(&self, other: &str) -> bool {
        self.bytes() == other.as_bytes() || (self.is_wire() && *self.utf8() == *other.as_bytes())
    }
}

impl PartialEq<&str> for TextRef<'_> {
    #[inline]
    fn eq(&self, other: &&str) -> bool {
        *self == **other
    }
}

impl fmt::Debug for TextRef<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&self.as_str(), formatter)
    }
}

impl fmt::Display for TextRef<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.as_str(), formatter)
    }
}

#[cfg(feature = "serde")]
impl serde::Serialize for TagString {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self)
    }
}

#[cold]
#[inline(never)]
pub(crate) fn too_long(text: &str) -> WriteError {
    WriteError::TooLong {
        len: u32::try_from(modified_length(text)).unwrap_or(u32::MAX),
        max: u16::MAX.into(),
    }
}

fn modified_length(text: &str) -> usize {
    text.bytes()
        .map(|byte| match byte {
            0 => 2,
            0xF0.. => 3,
            _ => 1,
        })
        .sum()
}

#[inline(always)]
pub(crate) fn is_plain(text: &[u8]) -> bool {
    #[inline(always)]
    fn odd(word: u64) -> u64 {
        (word | word.wrapping_sub(0x0101_0101_0101_0101)) & 0x8080_8080_8080_8080
    }
    let (words, _) = text.as_chunks::<8>();
    let fast = if let Some(&last) = text.last_chunk::<8>() {
        words
            .iter()
            .fold(odd(u64::from_ne_bytes(last)), |seen, &word| {
                seen | odd(u64::from_ne_bytes(word))
            })
            == 0
    } else if let (Some(&first), Some(&last)) = (text.first_chunk::<4>(), text.last_chunk::<4>()) {
        odd(u64::from(u32::from_ne_bytes(last)) << 32 | u64::from(u32::from_ne_bytes(first))) == 0
    } else {
        false
    };
    fast || is_plain_by_bytes(text)
}

#[inline(never)]
fn is_plain_by_bytes(text: &[u8]) -> bool {
    !text
        .iter()
        .fold(false, |odd, &byte| odd | (byte.wrapping_sub(1) >= 0xEF))
}

#[inline(always)]
pub(crate) fn string_length(length: usize) -> Result<[u8; 2], WriteError> {
    match u16::try_from(length) {
        Ok(length) => Ok(length.to_be_bytes()),
        Err(_) => Err(WriteError::TooLong {
            len: u32::try_from(length).unwrap_or(u32::MAX),
            max: u16::MAX.into(),
        }),
    }
}

#[inline(always)]
pub(crate) fn put_string(out: &mut impl Output, text: &str) -> Result<(), WriteError> {
    if is_plain(text.as_bytes()) {
        let length = string_length(text.len())?;
        out.reserve_bytes(2 + text.len());
        out.put_bytes(&length);
        out.put_bytes(text.as_bytes());
        Ok(())
    } else {
        put_modified(out, text)
    }
}

#[cold]
fn put_modified(out: &mut impl Output, text: &str) -> Result<(), WriteError> {
    let modified = modified_length(text);
    let length = string_length(modified)?;
    out.reserve_bytes(2 + modified);
    out.put_bytes(&length);
    put_units(out, text);
    Ok(())
}

pub(crate) fn put_units(out: &mut impl Output, text: &str) {
    let mut rest = text;
    while let Some(at) = rest.bytes().position(|byte| byte == 0 || byte >= 0xF0) {
        let Some((plain, odd)) = rest.split_at_checked(at) else {
            break;
        };
        out.put_bytes(plain.as_bytes());
        let mut characters = odd.chars();
        match characters.next() {
            Some('\0') => out.put_bytes(&[0xC0, 0x80]),
            Some(character) => {
                let mut units = [0; 2];
                for &mut unit in character.encode_utf16(&mut units) {
                    out.put_bytes(&[
                        0xE0 | (unit >> 12) as u8,
                        0x80 | ((unit >> 6) & 0x3F) as u8,
                        0x80 | (unit & 0x3F) as u8,
                    ]);
                }
            }
            None => {}
        }
        rest = characters.as_str();
    }
    out.put_bytes(rest.as_bytes());
}

#[inline(always)]
pub(crate) fn put_text<const HEAD: usize, const ALL: usize>(
    out: &mut impl Output,
    text: &TagString,
    head: [u8; HEAD],
) -> Result<(), WriteError> {
    let Text::Short(size, bytes) = &text.0 else {
        return long_text(out, text, &head);
    };
    if !size.plain() {
        return long_text(out, text, &head);
    }
    let mut all = [0; ALL];
    if let Some((to, rest)) = all.split_first_chunk_mut::<HEAD>()
        && let Some(([_, length], rest)) = rest.split_first_chunk_mut::<2>()
        && let Some(text) = rest.first_chunk_mut::<SHORT_TEXT>()
    {
        *to = head;
        *length = size.len() as u8;
        *text = *bytes;
    }
    out.put_padded(&all, HEAD + 2 + size.len());
    Ok(())
}

#[inline(never)]
fn long_text(out: &mut impl Output, text: &TagString, head: &[u8]) -> Result<(), WriteError> {
    out.put_bytes(head);
    put_string(out, text)
}
