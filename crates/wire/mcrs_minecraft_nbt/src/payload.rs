use alloc::boxed::Box;
use alloc::vec::Vec;
use core::ops::Range;

use crate::error::ReadError;
use crate::kind::{COMPOUND_ID, END_ID, INT_ID, Kind, STRING_ID};

pub(crate) const TABLE: u32 = 1 << 31;
pub(crate) const RARE: u32 = 1 << 31;
pub(crate) const FLAT: usize = 16;

pub(crate) type Slot = [u8; 8];

#[inline(always)]
pub(crate) fn slot(length: u32, inner: u32) -> Slot {
    (u64::from(length) | (u64::from(inner) << 32)).to_le_bytes()
}

#[inline(always)]
pub(crate) fn slot_length(slot: Slot) -> usize {
    u64::from_le_bytes(slot) as u32 as usize
}

#[inline(always)]
pub(crate) fn slot_inner(slot: Slot) -> usize {
    (u64::from_le_bytes(slot) >> 32) as usize
}

#[inline]
pub(crate) const fn fixed_size(kind: Kind) -> Option<usize> {
    match kind {
        Kind::Byte => Some(1),
        Kind::Short => Some(2),
        Kind::Int | Kind::Float => Some(4),
        Kind::Long | Kind::Double => Some(8),
        _ => None,
    }
}

#[inline]
pub(crate) fn take_array<const N: usize>(input: &mut &[u8]) -> Option<[u8; N]> {
    let (&head, tail) = input.split_first_chunk()?;
    *input = tail;
    Some(head)
}

#[inline]
pub(crate) fn take_string<'a>(input: &mut &'a [u8]) -> Option<&'a [u8]> {
    let &[high, low, ref text @ ..] = *input else {
        return None;
    };
    *input = text;
    input.split_off(..text_length(high, low))
}

#[inline(always)]
pub(crate) fn text_length(high: u8, low: u8) -> usize {
    if high == 0 {
        low.into()
    } else {
        long_text_length(high, low)
    }
}

#[cold]
#[inline(never)]
fn long_text_length(high: u8, low: u8) -> usize {
    u16::from_be_bytes([high, low]).into()
}

#[inline]
pub(crate) fn list_head(input: &mut &[u8]) -> Option<(u8, i32)> {
    let [element] = take_array(input)?;
    Some((element, i32::from_be_bytes(take_array(input)?)))
}

pub(crate) enum Extent {
    Indexed,
    Bytes(usize),
}

#[inline(always)]
pub(crate) fn extent(kind: Kind, payload: &[u8]) -> Option<Extent> {
    let mut head = payload;
    let elements = |head: &mut &[u8], size: usize| {
        let length = usize::try_from(i32::from_be_bytes(take_array(head)?)).ok()?;
        length.checked_mul(size)?.checked_add(4)
    };
    let bytes = match kind {
        Kind::Byte => 1,
        Kind::Short => 2,
        Kind::Int | Kind::Float => 4,
        Kind::Long | Kind::Double => 8,
        Kind::String => {
            let &[high, low, ..] = payload else {
                return None;
            };
            2 + text_length(high, low)
        }
        Kind::ByteArray => elements(&mut head, 1)?,
        Kind::IntArray => elements(&mut head, 4)?,
        Kind::LongArray => elements(&mut head, 8)?,
        Kind::List => {
            let (element, length) = list_head(&mut head)?;
            let size = match Kind::from_id(element).and_then(fixed_size) {
                Some(size) => size,
                None if length == 0 => 0,
                None => return Some(Extent::Indexed),
            };
            usize::try_from(length)
                .ok()?
                .checked_mul(size)?
                .checked_add(5)?
        }
        Kind::Compound => return Some(Extent::Indexed),
    };
    Some(Extent::Bytes(bytes))
}

#[inline]
pub(crate) fn root_kind(input: &mut &[u8]) -> Result<Kind, ReadError> {
    let [id] = take_array(input).ok_or(ReadError::UnexpectedEnd)?;
    match Kind::from_id(id) {
        Some(kind) => Ok(kind),
        None if id == END_ID => Err(ReadError::EndRoot),
        None => Err(ReadError::UnknownKind(id)),
    }
}

static FIXED: [u8; 256] = {
    let mut sizes = [0; 256];
    let mut id = 0;
    let mut rest: &mut [u8] = &mut sizes;
    while let [size, tail @ ..] = rest {
        if let Some(kind) = Kind::from_id(id)
            && let Some(fixed) = fixed_size(kind)
        {
            *size = fixed as u8;
        }
        id = id.wrapping_add(1);
        rest = tail;
    }
    sizes
};

#[inline(always)]
pub(crate) fn fixed(id: u8) -> usize {
    FIXED
        .get(usize::from(id))
        .copied()
        .unwrap_or_default()
        .into()
}

#[inline(always)]
fn rare(id: u8, value: &[u8], slots: &[Slot]) -> Option<(usize, usize)> {
    let fixed = fixed(id);
    if fixed != 0 {
        return Some((fixed, 0));
    }
    Some(match extent(Kind::from_id(id)?, value)? {
        Extent::Bytes(size) => (size, 0),
        Extent::Indexed => {
            let own = *slots.first()?;
            (slot_length(own), 1 + slot_inner(own))
        }
    })
}

#[inline(always)]
pub(crate) fn step<'a>(rest: &'a [u8], slots: &[Slot]) -> Option<(&'a [u8], usize, usize)> {
    let &[id, high, low, ref after @ ..] = rest else {
        return None;
    };
    let length = text_length(high, low);
    let (key, value) = after.split_at_checked(length)?;
    let (size, own) = if id == INT_ID {
        (4, 0)
    } else if id == STRING_ID {
        let &[high, low, ..] = value else { return None };
        (2 + text_length(high, low), 0)
    } else if id == COMPOUND_ID {
        let own = *slots.first()?;
        (slot_length(own), 1 + slot_inner(own))
    } else {
        rare(id, value, slots)?
    };
    Some((key, 3 + length + size, own))
}

#[inline(always)]
pub(crate) fn table(slots: &[Slot]) -> Option<(&[Slot], &[Slot])> {
    let size = u64::from_le_bytes(*slots.first()?) as u32;
    if size & TABLE == 0 {
        return None;
    }
    let (table, slots) = slots.split_at_checked((size & !TABLE) as usize)?;
    Some((slots, table.get(1..)?))
}

#[inline(always)]
pub(crate) fn split(slots: &[Slot]) -> (&[Slot], &[Slot]) {
    match table(slots) {
        Some(parts) => parts,
        None => (slots, &[]),
    }
}

#[inline(always)]
pub(crate) fn bare(slots: &[Slot]) -> &[Slot] {
    let (bare, _) = split(slots);
    bare
}

#[derive(Clone)]
pub(crate) struct Encoded(pub(crate) Box<[u8]>);

#[derive(Clone, Copy, Default)]
pub(crate) struct Head {
    pub(crate) start: u32,
    pub(crate) end: u32,
    pub(crate) slots: u32,
    pub(crate) count: u32,
    pub(crate) levels: u32,
}

impl Head {
    pub(crate) const SIZE: usize = 20;

    #[inline(always)]
    fn bytes(self) -> [u8; Self::SIZE] {
        let mut out = [0; Self::SIZE];
        for (to, v) in out.as_chunks_mut::<4>().0.iter_mut().zip([
            self.start,
            self.end,
            self.slots,
            self.count,
            self.levels,
        ]) {
            *to = v.to_le_bytes();
        }
        out
    }
}

#[cold]
#[inline(never)]
fn moved(start: u32) -> usize {
    start as usize
}

impl Encoded {
    #[inline]
    pub(crate) fn new(payload: &[u8], slots: &[Slot], levels: u32, slack: usize) -> Self {
        let mut v = Vec::with_capacity(payload.len() + slots.len() * 8 + Head::SIZE + slack);
        v.extend_from_slice(payload);
        v.extend_from_slice(slots.as_flattened());
        if slack != 0 {
            v.resize(v.len() + slack, 0);
        }
        v.extend_from_slice(
            &Head {
                start: 0,
                end: payload.len() as u32,
                slots: payload.len() as u32,
                count: slots.len() as u32,
                levels,
            }
            .bytes(),
        );
        Self(v.into_boxed_slice())
    }

    #[inline(always)]
    pub(crate) fn head(&self) -> Head {
        let Some(b) = self.0.last_chunk::<{ Head::SIZE }>() else {
            return Head::default();
        };
        let pair = |at: usize| {
            b.get(at..at + 8)
                .and_then(|b| b.first_chunk::<8>())
                .map_or(0, |b| u64::from_le_bytes(*b))
        };
        let (payload, slots) = (pair(0), pair(8));
        let levels = b.last_chunk::<4>().map_or(0, |b| u32::from_le_bytes(*b));
        Head {
            start: payload as u32,
            end: (payload >> 32) as u32,
            slots: slots as u32,
            count: (slots >> 32) as u32,
            levels,
        }
    }

    #[inline(always)]
    pub(crate) fn set_head(&mut self, h: Head) {
        if let Some(b) = self.0.last_chunk_mut::<{ Head::SIZE }>()
            && let ([payload, slots], levels) = b.as_chunks_mut::<8>()
            && let Some(levels) = levels.first_chunk_mut::<4>()
        {
            *payload = slot(h.start, h.end);
            *slots = slot(h.slots, h.count);
            *levels = h.levels.to_le_bytes();
        }
    }

    #[inline(always)]
    pub(crate) fn parts(&self) -> (&[u8], &[Slot], u32) {
        let h = self.head();
        let start = if h.start == 0 { 0 } else { moved(h.start) };
        let slots = h.slots as usize;
        let (Some(payload), Some(slots)) = (
            self.0.get(start..h.end as usize),
            self.0.get(slots..slots + h.count as usize * 8),
        ) else {
            moved(0);
            return (&[], &[], 0);
        };
        (payload, slots.as_chunks().0, h.levels)
    }

    pub(crate) fn splice(&mut self, from: usize, to: usize, own: Range<usize>, entry: &[u8]) {
        let mut h = self.head();
        let (_, all, _) = self.parts();
        let bare_count = bare(all).len() as u32;
        h.slots += (h.count - bare_count) * 8;
        h.count = bare_count;
        let (end, count) = ((h.end - h.start) as usize, h.count as usize - own.len());
        let grown = end + entry.len() - (to - from);
        let need = grown.max(end) + h.count as usize * 8 + Head::SIZE;
        if need > self.0.len() {
            let (payload, slots, _) = self.parts();
            *self = Self::new(payload, bare(slots), h.levels, need + 64 - end);
            h = self.head();
        }
        let v = &mut self.0;
        let slots = h.slots as usize;
        if h.start != 0 {
            shift(v, h.start as usize..h.end as usize, 0);
        }
        if !own.is_empty() {
            shift(
                v,
                slots + own.end * 8..slots + h.count as usize * 8,
                slots + own.start * 8,
            );
        }
        if grown >= end {
            if let &[one] = v
                .get(slots..slots + count * 8)
                .unwrap_or_default()
                .as_chunks::<8>()
                .0
            {
                if let Some(to) = v.get_mut(grown..).and_then(|v| v.first_chunk_mut::<8>()) {
                    *to = one;
                }
            } else if count != 0 {
                shift(v, slots..slots + count * 8, grown);
            }
        }
        if to == end - 1 {
            if let Some(last) = v.get_mut(from + entry.len()) {
                *last = END_ID;
            }
        } else {
            shift(v, to..end, from + entry.len());
        }
        if grown < end && count != 0 {
            shift(v, slots..slots + count * 8, grown);
        }
        if let Some(b) = v.get_mut(from..from + entry.len()) {
            copy(b, entry);
        }
        self.set_head(Head {
            start: 0,
            end: grown as u32,
            slots: grown as u32,
            count: count as u32,
            levels: h.levels,
        });
    }

    #[inline]
    pub(crate) fn append(&mut self, kind: Kind, key: &[u8], number: (u64, usize)) -> bool {
        let h = self.head();
        let end = h.end as usize;
        let grown = end + 3 + key.len() + number.1;
        if h.count > 1
            || h.start != 0
            || h.slots != h.end
            || key.len() > 22
            || grown + 16 + Head::SIZE > self.0.len()
        {
            return false;
        }
        let slot = self
            .0
            .get(end..end + 8)
            .and_then(|s| s.first_chunk::<8>())
            .copied()
            .unwrap_or_default();
        if let Some(to) = self.0.get_mut(end - 1..grown + 16) {
            if let [a, b, c, ..] = to {
                (*a, *b, *c) = (kind.id(), 0, key.len() as u8);
            }
            copy_small(to, 3, key);
            let at = 3 + key.len();
            put_word(to, at, number);
            if let Some((last, to)) = to
                .get_mut(at + number.1..)
                .and_then(<[u8]>::split_first_mut)
                && let Some(to) = to.first_chunk_mut::<8>()
            {
                *last = END_ID;
                *to = slot;
            }
        }
        self.set_head(Head {
            end: grown as u32,
            slots: grown as u32,
            ..h
        });
        true
    }
}

#[inline(always)]
pub(crate) fn put_word(to: &mut [u8], at: usize, (number, size): (u64, usize)) {
    if let Some(to) = to.get_mut(at..).and_then(|to| to.first_chunk_mut::<8>()) {
        *to = (number << (64 - 8 * size)).to_be_bytes();
    }
}

#[inline(always)]
pub(crate) fn copy_small(to: &mut [u8], at: usize, b: &[u8]) {
    let n = b.len();
    let Some(to) = to.get_mut(at..at + n) else {
        return;
    };
    if n > 16 {
        copy(to, b);
    } else if let (Some(x), Some(z)) = (b.first_chunk::<8>(), b.last_chunk::<8>()) {
        if let Some(to) = to.first_chunk_mut::<8>() {
            *to = *x;
        }
        if let Some(to) = to.last_chunk_mut::<8>() {
            *to = *z;
        }
    } else if let (Some(x), Some(z)) = (b.first_chunk::<4>(), b.last_chunk::<4>()) {
        if let Some(to) = to.first_chunk_mut::<4>() {
            *to = *x;
        }
        if let Some(to) = to.last_chunk_mut::<4>() {
            *to = *z;
        }
    } else {
        for (to, b) in to.iter_mut().zip(b) {
            *to = *b;
        }
    }
}

pub(crate) fn copy(to: &mut [u8], from: &[u8]) {
    for (slot, &byte) in to.iter_mut().zip(from) {
        *slot = byte;
    }
}

pub(crate) fn shift(bytes: &mut [u8], from: Range<usize>, to: usize) {
    if to < from.start {
        let distance = from.start - to;
        let place = bytes.get_mut(to..from.end).unwrap_or_default();
        let done = shift_down::<128>(place, distance, 0);
        let done = shift_down::<32>(place, distance, done);
        let done = shift_down::<8>(place, distance, done);
        shift_down::<1>(place, distance, done);
    } else {
        let distance = to - from.start;
        let left = from.len();
        let place = bytes
            .get_mut(from.start..from.end + distance)
            .unwrap_or_default();
        let left = shift_up::<128>(place, distance, left);
        let left = shift_up::<32>(place, distance, left);
        let left = shift_up::<8>(place, distance, left);
        shift_up::<1>(place, distance, left);
    }
}

#[inline(always)]
fn shift_down<const N: usize>(bytes: &mut [u8], distance: usize, mut done: usize) -> usize {
    while let Some(&block) = bytes
        .get(done + distance..)
        .and_then(<[u8]>::first_chunk::<N>)
        && let Some(to) = bytes.get_mut(done..).and_then(<[u8]>::first_chunk_mut::<N>)
    {
        *to = block;
        done += N;
    }
    done
}

#[inline(always)]
fn shift_up<const N: usize>(bytes: &mut [u8], distance: usize, mut left: usize) -> usize {
    while let Some(&block) = bytes.get(..left).and_then(<[u8]>::last_chunk::<N>)
        && let Some(to) = bytes
            .get_mut(..left + distance)
            .and_then(<[u8]>::last_chunk_mut::<N>)
    {
        *to = block;
        left -= N;
    }
    left
}
