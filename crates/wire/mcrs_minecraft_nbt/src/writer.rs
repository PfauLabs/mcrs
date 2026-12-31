use alloc::vec::Vec;

use crate::put::{check_level, copy, too_long};
use crate::{
    BYTE_ARRAY_ID, BYTE_ID, COMPOUND_ID, DOUBLE_ID, END_ID, FLOAT_ID, INT_ARRAY_ID, INT_ID,
    LIST_ID, LONG_ARRAY_ID, LONG_ID, SHORT_ID, STRING_ID, WriteError,
};

const NO_RECORD: u32 = u32::MAX;
const NO_KIND: u8 = u8::MAX;
const RECORD_BYTES: usize = 13;
const RECORD_NEXT: usize = 9;
const LIST_HEADER_BYTES: usize = 5;
const NEAR_BYTES: usize = 128;
const NEAR_COUNT: u32 = 16;
const SHORT_TEXT: usize = 32;
pub const LARGEST_NUMBER: usize = 16;
const LEAST_WINDOW: usize = 480;
const MOST_WINDOW: usize = 8192;
const MOST_AT_ONCE: usize = 1 << 24;
const LONGEST: usize = i32::MAX as usize;

#[derive(Clone, Copy)]
pub struct Done(u64);

impl Done {
    const OPTIONAL: u64 = 1 << 56;
    const WRAPPER_SHAPED: u64 = 1 << 57;

    #[inline(always)]
    #[must_use]
    pub const fn stored(at: u32, kind: u8, levels: u32) -> Self {
        Self(at as u64 | (kind as u64) << 32 | (levels as u64) << 40)
    }

    #[inline(always)]
    #[must_use]
    pub const fn optional(self) -> Self {
        Self(self.0 | Self::OPTIONAL)
    }

    #[inline(always)]
    #[must_use]
    pub const fn wrapper_shaped(self) -> Self {
        Self(self.0 | Self::WRAPPER_SHAPED)
    }

    #[inline(always)]
    #[must_use]
    pub const fn is_optional(self) -> bool {
        self.0 & Self::OPTIONAL != 0
    }

    #[inline(always)]
    #[must_use]
    pub const fn is_wrapper_shaped(self) -> bool {
        self.0 & Self::WRAPPER_SHAPED != 0
    }

    #[inline(always)]
    #[must_use]
    pub const fn at(self) -> u32 {
        self.0 as u32
    }

    #[inline(always)]
    #[must_use]
    pub const fn kind(self) -> u8 {
        (self.0 >> 32) as u8
    }

    #[inline(always)]
    #[must_use]
    pub const fn levels(self) -> u32 {
        (self.0 >> 40) as u16 as u32
    }

    #[inline(always)]
    #[must_use]
    pub const fn is_number(self) -> bool {
        matches!(self.kind(), BYTE_ID..=DOUBLE_ID)
    }

    #[inline(always)]
    #[must_use]
    pub const fn width(self) -> usize {
        match self.kind() {
            BYTE_ID => 1,
            SHORT_ID => 2,
            INT_ID | FLOAT_ID => 4,
            _ => 8,
        }
    }
}

pub struct Writer {
    bytes: Vec<u8>,
    start: usize,
    number: u64,
    first: u32,
    last: u32,
    too_large: bool,
}

#[derive(Clone, Copy)]
pub struct ListHead {
    header: u32,
    count: u32,
    kind: u8,
    noted: u32,
    levels: u32,
    level: u32,
}

impl Writer {
    #[inline]
    #[must_use]
    pub fn new(bytes: Vec<u8>) -> Self {
        let start = bytes.len();
        Self {
            bytes,
            start,
            number: 0,
            first: NO_RECORD,
            last: NO_RECORD,
            too_large: start > LONGEST,
        }
    }

    #[inline]
    #[must_use]
    pub fn start(&self) -> u32 {
        self.start as u32
    }

    #[inline]
    pub fn finish(mut self, end: u32) -> (Vec<u8>, Result<(), WriteError>) {
        self.bytes.truncate(end as usize);
        if self.first != NO_RECORD {
            unwind(&mut self.bytes, self.first);
        }
        if self.too_large || self.bytes.len() - self.start > LONGEST {
            self.bytes.truncate(self.start);
            return (self.bytes, Err(WriteError::TooLarge));
        }
        (self.bytes, Ok(()))
    }

    #[cold]
    #[must_use]
    pub fn abandon(mut self) -> Vec<u8> {
        self.bytes.truncate(self.start);
        self.bytes
    }

    #[cold]
    #[inline(never)]
    fn grow(&mut self, least: usize) {
        let written = least.saturating_sub(self.start);
        if self.too_large || written > LONGEST {
            self.too_large = true;
            return;
        }
        let mut length = least + (2 * written).clamp(LEAST_WINDOW, MOST_WINDOW);
        if least <= self.bytes.capacity() {
            length = length.min(self.bytes.capacity());
        }
        self.bytes.resize(length, 0);
    }

    #[inline(always)]
    fn room(&mut self, at: u32, len: usize) -> Option<&mut [u8]> {
        let from = at as usize;
        self.bytes.get_mut(from..from + len)
    }

    #[inline(always)]
    pub fn put<const N: usize>(&mut self, at: u32, bytes: [u8; N]) {
        match self.room(at, N).and_then(<[u8]>::first_chunk_mut) {
            Some(room) => *room = bytes,
            None => {
                self.grow(at as usize + N);
                if let Some(room) = self.room(at, N).and_then(<[u8]>::first_chunk_mut) {
                    *room = bytes;
                }
            }
        }
    }

    #[inline(always)]
    pub(crate) fn put_ends<const N: usize>(
        &mut self,
        at: u32,
        len: usize,
        first: [u8; N],
        last: [u8; N],
    ) {
        let Some(room) = self.room(at, len) else {
            self.put(at, first);
            self.put(at + (len - N) as u32, last);
            return;
        };
        if let Some(slot) = room.first_chunk_mut() {
            *slot = first;
        }
        if let Some(slot) = room.last_chunk_mut() {
            *slot = last;
        }
    }

    #[inline(always)]
    pub(crate) fn put_words<const N: usize>(&mut self, at: u32, words: [u64; N]) {
        let Some(room) = self.room(at, 8 * N) else {
            for (index, word) in words.into_iter().enumerate() {
                self.put(at + 8 * index as u32, word.to_le_bytes());
            }
            return;
        };
        for (slot, word) in room.as_chunks_mut::<8>().0.iter_mut().zip(words) {
            *slot = word.to_le_bytes();
        }
    }

    #[inline(always)]
    pub fn hold_number<const N: usize>(&mut self, bytes: [u8; N]) {
        self.number = bytes
            .into_iter()
            .rev()
            .fold(0, |word, byte| word << 8 | u64::from(byte));
    }

    #[inline(always)]
    pub(crate) fn number(&self) -> u64 {
        self.number
    }

    #[inline(always)]
    #[must_use]
    pub fn store(&mut self, at: u32, done: Done) -> u32 {
        if done.is_number() {
            self.store_number(at, done)
        } else {
            done.at()
        }
    }

    #[cold]
    #[inline]
    fn store_number(&mut self, at: u32, done: Done) -> u32 {
        let number = self.number;
        match done.width() {
            1 => self.put(at, (number as u8).to_le_bytes()),
            2 => self.put(at, (number as u16).to_le_bytes()),
            4 => self.put(at, (number as u32).to_le_bytes()),
            _ => self.put(at, number.to_le_bytes()),
        }
        at.wrapping_add(done.width() as u32)
    }

    #[inline(always)]
    pub fn text(&mut self, at: u32, text: &str) -> Result<u32, WriteError> {
        self.short_text(at, text).ok_or_else(|| too_long(text))
    }

    #[inline]
    fn short_text(&mut self, at: u32, text: &str) -> Option<u32> {
        let bytes = text.as_bytes();
        let len = bytes.len();
        let end = at.wrapping_add(2 + len as u32);
        if len > SHORT_TEXT {
            return self.modified(at as usize, text);
        }
        let Some((head, room)) = self
            .bytes
            .get_mut(at as usize..at as usize + 2 + SHORT_TEXT)
            .and_then(|room| room.split_first_chunk_mut::<2>())
        else {
            return self.modified(at as usize, text);
        };
        *head = (len as u16).to_be_bytes();
        let room = room.get_mut(..len).unwrap_or_default();
        macro_rules! ends {
            ($($size:literal)*) => {$(
                if let (Some(first), Some(last)) =
                    (bytes.first_chunk::<$size>(), bytes.last_chunk::<$size>())
                {
                    if let Some(room) = room.first_chunk_mut() {
                        *room = *first;
                    }
                    if let Some(room) = room.last_chunk_mut() {
                        *room = *last;
                    }
                    if is_plain_pair(first, last) {
                        return Some(end);
                    }
                    return self.modified(at as usize, text);
                }
            )*};
        }
        ends!(16 8 4 2 1);
        Some(end)
    }

    #[inline(never)]
    fn modified(&mut self, start: usize, text: &str) -> Option<u32> {
        #[inline(always)]
        fn odd(word: u64) -> u64 {
            const ONES: u64 = u64::from_ne_bytes([1; 8]);
            const HIGH: u64 = u64::from_ne_bytes([0x80; 8]);
            let four = word & (word << 1) & (word << 2) & (word << 3);
            (four | (word.wrapping_sub(ONES) & !word)) & HIGH
        }
        let bytes = text.as_bytes();
        if bytes.len() > u16::MAX.into() {
            return None;
        }
        let first = start + 2;
        let most = first + 2 * bytes.len() + 16;
        if self.bytes.len() < most {
            self.grow(most);
        }
        let out = self.bytes.get_mut(first..most)?;
        let mut to = 0;
        let mut from = 0;
        while from < bytes.len() {
            let rest = bytes.get(from..)?;
            let (block, len) = match rest.first_chunk::<16>() {
                Some(block) => (*block, 16),
                None => {
                    let mut block = [1; 16];
                    copy(&mut block, rest);
                    (block, rest.len())
                }
            };
            *out.get_mut(to..to + 16)?.first_chunk_mut()? = block;
            let word = u128::from_le_bytes(block);
            let (low, high) = (odd(word as u64), odd((word >> 64) as u64));
            let plain = if low != 0 {
                low.trailing_zeros() as usize / 8
            } else {
                8 + high.trailing_zeros() as usize / 8
            };
            if plain >= len {
                to += len;
                from += len;
                continue;
            }
            to += plain;
            from += plain;
            match bytes.get(from..)?.first_chunk::<4>() {
                Some(&[a, b, c, d]) if a != 0 => {
                    let high = ((u16::from(a) & 7) << 8
                        | (u16::from(b) & 0x3F) << 2
                        | (u16::from(c) & 0x3F) >> 4)
                        - 0x40;
                    *out.get_mut(to..to + 6)?.first_chunk_mut()? = [
                        0xED,
                        0xA0 | (high >> 6) as u8,
                        0x80 | (high & 0x3F) as u8,
                        0xED,
                        0xB0 | c & 0x0F,
                        d,
                    ];
                    to += 6;
                    from += 4;
                }
                _ => {
                    *out.get_mut(to..to + 2)?.first_chunk_mut()? = [0xC0, 0x80];
                    to += 2;
                    from += 1;
                }
            }
        }
        let length = u16::try_from(to).ok()?;
        self.put(start as u32, length.to_be_bytes());
        Some((first + to) as u32)
    }

    #[inline(always)]
    pub fn bytes(&mut self, at: u32, bytes: &[u8]) -> u32 {
        let from = at as usize;
        if self.bytes.len() < from {
            self.grow(from);
        }
        self.bytes.truncate(from);
        if self.too_large || bytes.len() > LONGEST {
            self.too_large = true;
            return at;
        }
        self.bytes.extend_from_slice(bytes);
        self.bytes.len() as u32
    }

    #[inline(always)]
    pub fn items<const N: usize, I: Iterator, E: From<WriteError>>(
        &mut self,
        at: u32,
        items: I,
        bytes: impl Fn(I::Item) -> Result<[u8; N], E>,
    ) -> Result<u32, E> {
        let (count, most) = items.size_hint();
        if most != Some(count) || count > MOST_AT_ONCE {
            let mut end = at;
            for item in items {
                self.put(end, bytes(item)?);
                end = end.wrapping_add(N as u32);
            }
            return Ok(end);
        }
        let from = at as usize;
        let to = from + count * N;
        if self.bytes.len() < to {
            self.grow(to);
        }
        let room = self.bytes.get_mut(from..to).unwrap_or_default();
        let mut failed = None;
        let mut seen = 0;
        items
            .inspect(|_| seen += 1)
            .zip(room.as_chunks_mut::<N>().0)
            .for_each(|(item, slot)| match bytes(item) {
                Ok(bytes) => *slot = bytes,
                Err(error) => failed = Some(error),
            });
        match failed {
            Some(error) => Err(error),
            None if seen > count => Err(WriteError::Length.into()),
            None => Ok(at.wrapping_add((seen * N) as u32)),
        }
    }

    #[inline(always)]
    #[must_use]
    pub fn last_record(&self) -> u32 {
        self.last
    }

    #[inline(always)]
    #[must_use]
    pub fn list(&self, header: u32, level: u32) -> ListHead {
        ListHead {
            header,
            count: 0,
            kind: NO_KIND,
            noted: self.last,
            levels: 0,
            level,
        }
    }

    #[cold]
    #[inline(never)]
    fn push_odd(
        &mut self,
        mut list: ListHead,
        at: u32,
        last: u32,
        done: Done,
    ) -> Result<Done, WriteError> {
        let kind = done.kind();
        if kind == END_ID {
            return Err(WriteError::EndTag);
        }
        if list.kind == NO_KIND {
            list.kind = kind;
        }
        let changes = list.kind != COMPOUND_ID;
        let wraps = kind != COMPOUND_ID || done.is_wrapper_shaped();
        let mut gap = 0;
        let near = is_near(&list, at);
        if changes {
            check_level(list.level + list.levels + 1)?;
            gap += if near {
                4 * list.count
            } else {
                RECORD_BYTES as u32
            };
        }
        if wraps {
            check_level(list.level + done.levels() + 1)?;
            gap += 3;
        }
        let end = if done.is_number() { at } else { done.at() };
        self.open_gap(at as usize, end as usize, gap, last);
        if changes {
            if near {
                wrap_near(self, at as usize, &list);
            } else {
                put_record(self, at, &list);
            }
            list.levels += 1;
        }
        let mut to = end + gap;
        if wraps {
            self.put(at + gap - 3, [kind, 0, 0]);
            to = self.store(at + gap, Done::stored(to, kind, 0));
            self.put(to, [END_ID]);
            to += 1;
        }
        let levels = list.levels.max(done.levels() + u32::from(wraps));
        Ok(Done::stored(to, COMPOUND_ID, levels))
    }

    fn open_gap(&mut self, from: usize, end: usize, shift: u32, tail: u32) {
        let to = from + shift as usize;
        let most = end + shift as usize;
        if self.bytes.len() < most {
            self.grow(most);
        }
        move_within(&mut self.bytes, from, to, end - from);
        let mut record = match tail {
            NO_RECORD => self.first,
            tail => word(&self.bytes, tail as usize + RECORD_NEXT),
        };
        if record != NO_RECORD {
            link(self, tail, record + shift);
            self.last += shift;
        }
        while record != NO_RECORD {
            let at = record + shift;
            let header = word(&self.bytes, at as usize);
            self.put(at, (header + shift).to_be_bytes());
            let next = word(&self.bytes, at as usize + RECORD_NEXT);
            if next != NO_RECORD {
                self.put(at + RECORD_NEXT as u32, (next + shift).to_be_bytes());
            }
            record = next;
        }
    }
}

impl ListHead {
    #[inline(always)]
    #[must_use]
    pub fn level(&self) -> u32 {
        self.level
    }

    #[inline(always)]
    pub fn push(
        &mut self,
        writer: &mut Writer,
        at: u32,
        last: u32,
        done: Done,
    ) -> Result<u32, WriteError> {
        let kind = done.kind();
        if done.is_wrapper_shaped() || kind == END_ID || (self.kind != kind && self.kind != NO_KIND)
        {
            let list = writer.push_odd(*self, at, last, done)?;
            self.kind = COMPOUND_ID;
            self.levels = list.levels();
            self.count = self.count.wrapping_add(1);
            return Ok(list.at());
        }
        self.kind = kind;
        self.levels = self.levels.max(done.levels());
        self.count = self.count.wrapping_add(1);
        Ok(writer.store(at, done))
    }

    #[inline(always)]
    #[must_use]
    pub fn close(self, writer: &mut Writer, at: u32) -> Done {
        let kind = if self.kind == NO_KIND {
            END_ID
        } else {
            self.kind
        };
        let count = self.count.to_be_bytes();
        writer.put(self.header, [kind]);
        writer.put(self.header + 1, count);
        Done::stored(at, LIST_ID, self.levels + 1)
    }
}

fn is_near(list: &ListHead, at: u32) -> bool {
    at - list.header <= NEAR_BYTES as u32
        && list.count <= NEAR_COUNT
        && (fixed_width(list.kind) != 0 || list.kind == STRING_ID)
}

#[inline(always)]
fn is_plain_pair<const N: usize>(first: &[u8; N], last: &[u8; N]) -> bool {
    first.iter().zip(last).fold(true, |plain, (&first, &last)| {
        plain & (first.cast_signed() > 0) & (last.cast_signed() > 0)
    })
}

fn wrap_near(writer: &mut Writer, at: usize, list: &ListHead) -> Option<()> {
    let from = list.header as usize + LIST_HEADER_BYTES;
    let mut held = [0; NEAR_BYTES];
    let held = held.get_mut(..at - from)?;
    copy(held, writer.bytes.get(from..)?);
    let mut held = &*held;
    let mut to = from;
    for _ in 0..list.count {
        let length = match fixed_width(list.kind) {
            0 => 2 + usize::from(u16::from_be_bytes(*held.first_chunk()?)),
            width => width,
        };
        let (value, rest) = held.split_at_checked(length)?;
        writer.put(to as u32, [list.kind, 0, 0]);
        copy(writer.bytes.get_mut(to + 3..)?, value);
        to += 3 + length;
        writer.put(to as u32, [END_ID]);
        to += 1;
        held = rest;
    }
    Some(())
}

fn put_record(writer: &mut Writer, at: u32, list: &ListHead) {
    let next = match list.noted {
        NO_RECORD => writer.first,
        noted => word(&writer.bytes, noted as usize + RECORD_NEXT),
    };
    writer.put(at, list.header.to_be_bytes());
    writer.put(at + 4, [list.kind]);
    writer.put(at + 5, list.count.to_be_bytes());
    writer.put(at + RECORD_NEXT as u32, next.to_be_bytes());
    link(writer, list.noted, at);
    if next == NO_RECORD {
        writer.last = at;
    }
}

#[inline]
fn word(out: &[u8], at: usize) -> u32 {
    match out.get(at..).and_then(<[u8]>::first_chunk) {
        Some(bytes) => u32::from_be_bytes(*bytes),
        None => NO_RECORD,
    }
}

fn link(writer: &mut Writer, after: u32, to: u32) {
    match after {
        NO_RECORD => writer.first = to,
        after => writer.put(after + RECORD_NEXT as u32, to.to_be_bytes()),
    }
}

fn move_within(out: &mut [u8], from: usize, to: usize, length: usize) {
    const STEP: usize = 64;
    let mut block = [0; STEP];
    let mut done = 0;
    while done < length {
        let step = (length - done).min(STEP);
        let at = if to > from {
            length - done - step
        } else {
            done
        };
        let source = out.get(from + at..).unwrap_or_default();
        match source.first_chunk() {
            Some(chunk) => block = *chunk,
            None => {
                for (slot, &byte) in block.iter_mut().zip(source) {
                    *slot = byte;
                }
            }
        }
        let target = out.get_mut(to + at..).unwrap_or_default();
        match target.first_chunk_mut() {
            Some(chunk) if step == STEP => *chunk = block,
            _ => {
                for (slot, &byte) in target.iter_mut().zip(block.iter().take(step)) {
                    *slot = byte;
                }
            }
        }
        done += step;
    }
}

struct Unwind<'a> {
    out: &'a mut Vec<u8>,
    read: usize,
    write: usize,
    shift: usize,
    next: u32,
}

#[cold]
fn unwind(out: &mut Vec<u8>, first: u32) {
    let mut record = first;
    let mut shift = 0;
    while record != NO_RECORD {
        shift += 4 * word(out, record as usize + 5) as usize;
        record = word(out, record as usize + RECORD_NEXT);
    }
    let start = word(out, first as usize) as usize;
    let end = out.len();
    out.resize(end + shift, 0);
    move_within(out, start, start + shift, end.saturating_sub(start));
    let mut pass = Unwind {
        out,
        read: start + shift,
        write: start,
        shift,
        next: first,
    };
    while let Some(header) = pass.next_header() {
        pass.copy(header.saturating_sub(pass.read));
        pass.changed_list();
    }
    pass.copy(pass.out.len() - pass.read);
    let written = pass.write;
    pass.out.truncate(written);
}

impl Unwind<'_> {
    fn next_header(&self) -> Option<usize> {
        (self.next != NO_RECORD)
            .then(|| word(self.out, self.next as usize + self.shift) as usize + self.shift)
    }

    #[inline]
    fn copy(&mut self, length: usize) {
        let end = (self.read + length).min(self.out.len());
        let length = end - self.read;
        match self.out.split_at_mut_checked(self.read) {
            Some((free, rest)) if self.write + length <= self.read => {
                if let Some(to) = free.get_mut(self.write..) {
                    for (slot, &byte) in to.iter_mut().zip(rest.iter().take(length)) {
                        *slot = byte;
                    }
                }
            }
            _ if self.read != self.write => move_within(self.out, self.read, self.write, length),
            _ => {}
        }
        self.read = end;
        self.write += length;
    }

    #[inline(always)]
    fn put(&mut self, bytes: &[u8]) {
        if let Some(free) = self.out.get_mut(self.write..) {
            copy(free, bytes);
        }
        self.write += bytes.len();
    }

    fn changed_list(&mut self) -> u32 {
        let record = self.next as usize + self.shift;
        let kind = self.out.get(record + 4).copied().unwrap_or(END_ID);
        let before = word(self.out, record + 5);
        self.next = word(self.out, record + RECORD_NEXT);
        let count = word(self.out, self.read + 1);
        self.copy(LIST_HEADER_BYTES);
        match fixed_width(kind) {
            1 => self.wrap_scalars::<1>(kind, before),
            2 => self.wrap_scalars::<2>(kind, before),
            4 => self.wrap_scalars::<4>(kind, before),
            8 => self.wrap_scalars::<8>(kind, before),
            _ => {
                for _ in 0..before {
                    self.put(&[kind, 0, 0]);
                    self.value(kind);
                    self.put(&[END_ID]);
                }
            }
        }
        self.read += RECORD_BYTES;
        count.saturating_sub(before)
    }

    fn wrap_scalars<const W: usize>(&mut self, kind: u8, count: u32) {
        for _ in 0..count {
            let Some(&value) = self.out.get(self.read..).and_then(<[u8]>::first_chunk::<W>) else {
                return;
            };
            self.put(&[kind, 0, 0]);
            self.put(&value);
            self.put(&[END_ID]);
            self.read += W;
        }
    }

    fn value(&mut self, kind: u8) {
        match kind {
            LIST_ID => self.list(),
            COMPOUND_ID => self.compound(),
            _ => self.flat(kind),
        }
    }

    #[inline(never)]
    fn flat(&mut self, kind: u8) {
        let length = word(self.out, self.read) as usize;
        let length = match kind {
            STRING_ID => 2 + (length >> 16),
            BYTE_ARRAY_ID => 4 + length,
            INT_ARRAY_ID => 4 + 4 * length,
            LONG_ARRAY_ID => 4 + 8 * length,
            _ => fixed_width(kind),
        };
        self.copy(length);
    }

    fn list(&mut self) {
        if self.next_header() == Some(self.read) {
            for _ in 0..self.changed_list() {
                self.compound();
            }
            return;
        }
        let kind = self.out.get(self.read).copied().unwrap_or(END_ID);
        let count = word(self.out, self.read + 1);
        self.copy(LIST_HEADER_BYTES);
        match fixed_width(kind) {
            0 => {
                for _ in 0..count {
                    self.value(kind);
                }
            }
            width => self.copy(width * count as usize),
        }
    }

    fn compound(&mut self) {
        loop {
            let kind = self.out.get(self.read).copied().unwrap_or(END_ID);
            if kind == END_ID {
                self.copy(1);
                return;
            }
            let key = word(self.out, self.read + 1) >> 16;
            self.copy(3 + key as usize);
            self.value(kind);
        }
    }
}

#[inline]
fn fixed_width(kind: u8) -> usize {
    match kind {
        BYTE_ID => 1,
        SHORT_ID => 2,
        INT_ID | FLOAT_ID => 4,
        LONG_ID | DOUBLE_ID => 8,
        _ => 0,
    }
}

const ROOM: usize = 32;

#[derive(Clone, Copy)]
pub struct Held {
    low: u128,
    high: u128,
    len: usize,
}

impl Held {
    pub const EMPTY: Self = Self {
        low: 0,
        high: 0,
        len: 0,
    };

    pub const LONGEST_KEY: usize = ROOM - 3;

    #[inline(always)]
    #[must_use]
    pub fn len(&self) -> usize {
        self.len
    }

    #[inline(always)]
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    #[inline(always)]
    pub fn reserve(&mut self, writer: &mut Writer, at: &mut u32, len: usize) {
        if self.len + len > ROOM {
            self.flush(writer, at);
        }
    }

    #[inline(always)]
    fn append(&mut self, bytes: u128, len: usize) {
        if self.len == 0 {
            self.low = bytes;
        } else if self.len < 16 {
            self.low |= bytes << (8 * self.len);
            self.high |= bytes >> (128 - 8 * self.len);
        } else if self.len == 16 {
            self.high = bytes;
        } else if self.len < ROOM {
            self.high |= bytes << (8 * (self.len - 16));
        }
        self.len += len;
    }

    #[inline(always)]
    pub fn push_head(&mut self, kind: u8, key: &str) {
        let len = key.len() + 3;
        self.append(head_part(kind, key, 0), len.min(16));
        if len > 16 {
            self.append(head_part(kind, key, 16), len - 16);
        }
    }

    #[inline(always)]
    pub fn push_number(&mut self, writer: &mut Writer, at: &mut u32, done: Done) {
        let width = done.width();
        self.reserve(writer, at, width);
        self.append(u128::from(writer.number()), width);
    }

    #[inline(always)]
    pub fn push_end(&mut self, writer: &mut Writer, at: &mut u32) {
        self.reserve(writer, at, 1);
        self.append(0, 1);
    }

    #[inline(always)]
    pub fn flush(&mut self, writer: &mut Writer, at: &mut u32) {
        let len = self.len;
        let [a, b] = halves(self.low);
        let [c, d] = halves(self.high);
        if len == 0 {
        } else if len == 1 {
            writer.put(*at, (a as u8).to_le_bytes());
        } else if len == 2 {
            writer.put(*at, (a as u16).to_le_bytes());
        } else if len <= 4 {
            writer.put(*at, (a as u32).to_le_bytes());
        } else if len <= 8 {
            writer.put(*at, a.to_le_bytes());
        } else if len <= 16 {
            writer.put(*at, self.low.to_le_bytes());
        } else if len <= 24 {
            writer.put_words(*at, [a, b, c]);
        } else {
            writer.put_words(*at, [a, b, c, d]);
        }
        *at = at.wrapping_add(len as u32);
        *self = Self::EMPTY;
    }

    #[inline(always)]
    pub fn store_before(self, writer: &mut Writer, at: u32) {
        let len = self.len;
        let low = self.low;
        if len == 0 {
        } else if len == 1 {
            writer.put(at, (low as u8).to_le_bytes());
        } else if len < 4 {
            let last = low >> (8 * (len - 2));
            writer.put_ends(
                at,
                len,
                (low as u16).to_le_bytes(),
                (last as u16).to_le_bytes(),
            );
        } else if len < 8 {
            let last = low >> (8 * (len - 4));
            writer.put_ends(
                at,
                len,
                (low as u32).to_le_bytes(),
                (last as u32).to_le_bytes(),
            );
        } else if len < 16 {
            let last = low >> (8 * (len - 8));
            writer.put_ends(
                at,
                len,
                (low as u64).to_le_bytes(),
                (last as u64).to_le_bytes(),
            );
        } else if len == 16 {
            writer.put(at, low.to_le_bytes());
        } else if len < ROOM {
            let last = low >> (8 * (len - 16)) | self.high << (8 * (ROOM - len));
            writer.put_ends(at, len, low.to_le_bytes(), last.to_le_bytes());
        } else {
            writer.put_ends(at, len, low.to_le_bytes(), self.high.to_le_bytes());
        }
    }
}

#[inline(always)]
fn halves(word: u128) -> [u64; 2] {
    [word as u64, (word >> 64) as u64]
}

#[inline(always)]
fn head_part(kind: u8, key: &str, from: usize) -> u128 {
    #[inline(always)]
    fn byte(kind: u8, key: &[u8], at: usize) -> u8 {
        match at {
            0 => kind,
            1 => 0,
            2 => key.len() as u8,
            _ => key.get(at - 3).copied().unwrap_or(0),
        }
    }
    #[inline(always)]
    fn word(kind: u8, key: &[u8], at: usize) -> u64 {
        u64::from_le_bytes([
            byte(kind, key, at),
            byte(kind, key, at + 1),
            byte(kind, key, at + 2),
            byte(kind, key, at + 3),
            byte(kind, key, at + 4),
            byte(kind, key, at + 5),
            byte(kind, key, at + 6),
            byte(kind, key, at + 7),
        ])
    }
    let key = key.as_bytes();
    u128::from(word(kind, key, from)) | u128::from(word(kind, key, from + 8)) << 64
}
