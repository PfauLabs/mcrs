use alloc::boxed::Box;
use alloc::vec::Vec;
use core::ops::{Range, RangeInclusive};

use crate::error::ReadError;
use crate::kind::{COMPOUND_ID, END_ID, INT_ID, Kind, STRING_ID};

pub(crate) const RARE: u32 = 1 << 31;

pub(crate) type Slot = [u8; 8];

const TABLE: u64 = 1 << 63;
const PLAIN: u64 = 1 << 32;
const LEAST_ELEMENTS: u32 = 8;
const MOVED: usize = 1 << 16;
pub(crate) const OPENED: usize = 512;
const SLACK: usize = 64;
const LEAST_ROOM: usize = 32;
pub(crate) const GROUP: usize = 9;
pub(crate) const VACANT: u8 = 0x80;
const VACANT_LANES: u64 = u64::from_le_bytes([VACANT; 8]);
const EMPTY_KEY: u8 = 0x81;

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
fn word(slot: Slot) -> u64 {
    u64::from_le_bytes(slot)
}

#[inline(always)]
pub(crate) fn is_table_head(head: Slot) -> bool {
    word(head) & TABLE != 0
}

#[inline(always)]
pub(crate) fn has_table(slots: &[Slot]) -> bool {
    slots.first().is_some_and(|head| is_table_head(*head))
}

#[inline(always)]
pub(crate) fn is_plain_table(head: Slot) -> bool {
    word(head) >> 32 == (TABLE | PLAIN) >> 32
}

#[inline]
pub(crate) fn table_size(slots: &[Slot], kind: Kind) -> usize {
    if !has_table(slots) {
        return 0;
    }
    if kind == Kind::List {
        return 1 + slots.first().map_or(0, |head| slot_length(*head));
    }
    let mut at = 0;
    while let Some(tags) = slots.get(at) {
        if tags.last() == Some(&VACANT) {
            let vacant = (word(*tags) ^ VACANT_LANES).leading_zeros() / 8;
            return at + GROUP - vacant as usize;
        }
        at += GROUP;
    }
    at
}

#[inline]
pub(crate) fn bare(slots: &[Slot], kind: Kind) -> &[Slot] {
    slots.get(table_size(slots, kind)..).unwrap_or_default()
}

#[inline(always)]
pub(crate) fn key_tag(key: &[u8]) -> u8 {
    match (key.first(), key.last()) {
        (Some(first), Some(last)) => mixed_tag(*first, *last, key.len()),
        _ => EMPTY_KEY,
    }
}

#[inline(always)]
fn mixed_tag(first: u8, last: u8, length: usize) -> u8 {
    (2 * (usize::from(first) + 2 * usize::from(last) + length)) as u8 | EMPTY_KEY
}

#[inline(always)]
fn tag_at(input: &[u8], entry: usize) -> u8 {
    let Some(&[_, high, low, first]) = input.get(entry..).and_then(|b| b.first_chunk()) else {
        return EMPTY_KEY;
    };
    let length = text_length(high, low);
    match input.get(entry + 2 + length) {
        Some(last) if length != 0 => mixed_tag(first, *last, length),
        _ => EMPTY_KEY,
    }
}

#[inline(always)]
fn room(slots: &mut Vec<Slot>, first: usize, size: usize) -> &mut [Slot] {
    let end = slots.len();
    slots.resize(end + size, Slot::default());
    let own = slots.get_mut(first..).unwrap_or_default();
    shift(own.as_flattened_mut(), 0..(end - first) * 8, size * 8);
    own.get_mut(..size).unwrap_or_default()
}

#[inline(always)]
pub(crate) fn index_small(
    input: &[u8],
    start: usize,
    count: usize,
    slots: &mut Vec<Slot>,
    first: usize,
) {
    let size = count + 1;
    let own = slots.len() - first;
    slots.extend_from_slice(&[Slot::default(); 8]);
    slots.truncate(first + own + size);
    let all = slots.get_mut(first..).unwrap_or_default();
    for at in (0..own).rev() {
        let slot = all.get(at).copied().unwrap_or_default();
        if let Some(to) = all.get_mut(at + size) {
            *to = slot;
        }
    }
    let Some((head, all)) = all.split_first_mut() else {
        return;
    };
    let mut tags = VACANT_LANES;
    let (mut from, mut slot) = (start, count);
    for lane in 0..count {
        let Some(&[id, high, low, first]) = input.get(from..).and_then(|b| b.first_chunk()) else {
            return;
        };
        let length = text_length(high, low);
        let value = from + 3 + length;
        let Some(&[last, high, low]) = input.get(value - 1..).and_then(|b| b.first_chunk()) else {
            return;
        };
        let tag = if length == 0 {
            EMPTY_KEY
        } else {
            mixed_tag(first, last, length)
        };
        tags ^= u64::from(tag ^ VACANT) << (8 * lane);
        if let Some(entry) = all.get_mut(lane) {
            *entry = self::slot((from - start) as u32, slot as u32 + 1);
        }
        let (size, inner) = if id == INT_ID {
            (4, 0)
        } else if id == STRING_ID {
            (2 + text_length(high, low), 0)
        } else if id == COMPOUND_ID {
            let own = all.get(slot).copied().unwrap_or_default();
            (slot_length(own), 1 + slot_inner(own))
        } else {
            let value = input.get(value..).unwrap_or_default();
            let Some(sizes) = rare(id, value, all.get(slot..).unwrap_or_default()) else {
                return;
            };
            sizes
        };
        from = value + size;
        slot += inner;
    }
    *head = tags.to_le_bytes();
}

#[inline(always)]
pub(crate) fn index_compound(
    input: &[u8],
    start: usize,
    entries: &[u64],
    slots: &mut Vec<Slot>,
    first: usize,
) {
    let size = entries.len() + entries.len() / 8 + 1;
    let base = word(slot(start as u32, first as u32)).wrapping_sub((size as u64) << 32);
    let mut lanes = entries.chunks(8);
    for group in room(slots, first, size).chunks_mut(GROUP) {
        let Some((tags, group)) = group.split_first_mut() else {
            return;
        };
        *tags = [VACANT; 8];
        let entries = lanes.next().unwrap_or_default();
        for ((to, entry), tag) in group.iter_mut().zip(entries).zip(tags) {
            *to = entry.wrapping_sub(base).to_le_bytes();
            *tag = tag_at(input, *entry as u32 as usize);
        }
    }
}

pub(crate) fn index_list(
    payload: &[u8],
    least: usize,
    slots: &mut Vec<Slot>,
    first: usize,
    plain: bool,
) {
    let Some(&[COMPOUND_ID, a, b, c, d]) = payload.first_chunk() else {
        return;
    };
    let count = u32::from_be_bytes([a, b, c, d]);
    if count < LEAST_ELEMENTS || (count as usize) < least {
        return;
    }
    let size = 1 + count as usize;
    room(slots, first, size);
    let Some((table, own)) = slots
        .get_mut(first..)
        .and_then(|slots| slots.split_at_mut_checked(size))
    else {
        return;
    };
    let Some((head, table)) = table.split_first_mut() else {
        return;
    };
    *head = (TABLE | if plain { PLAIN } else { 0 } | u64::from(count)).to_le_bytes();
    let (mut start, mut at) = (5, 0);
    for entry in table {
        *entry = slot(start as u32, (at + size) as u32);
        let child = own.get(at).copied().unwrap_or_default();
        start += slot_length(child);
        at += 1 + slot_inner(child);
    }
}

#[inline]
pub(crate) fn indexed_element(slots: &[Slot], index: usize) -> Option<(usize, usize)> {
    let entry = *slots.get(1 + index)?;
    let slot = slot_inner(entry).checked_sub(table_size(slots, Kind::List))?;
    Some((slot_length(entry), slot))
}

#[derive(Clone, Default)]
pub(crate) struct Encoded(pub(crate) Box<[u8]>);

#[derive(Clone, Copy, Default)]
pub(crate) struct Head {
    pub(crate) start: u32,
    pub(crate) slots: u32,
    pub(crate) levels: u32,
    pub(crate) length: u32,
    pub(crate) count: u32,
}

impl Head {
    pub(crate) const SIZE: usize = 20;
    const SIZES: usize = Self::SIZE - 8;

    #[inline(always)]
    pub(crate) fn is_taken(self) -> bool {
        self.slots != Self::SIZE as u32
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Place {
    pub id: u8,
    pub start: usize,
    pub value: usize,
    pub end: usize,
    pub slot: usize,
    pub slots: usize,
}

const AFTER_SLOTS: Slot = [0; 8];

#[inline(always)]
fn put_slot(to: &mut [u8], at: usize, slot: Slot) {
    if let Some(to) = to.get_mut(at..at + 8).and_then(<[u8]>::first_chunk_mut) {
        *to = slot;
    }
}

pub(crate) const SPARED: RangeInclusive<usize> = 4 * 1024..=1024 * 1024;

impl Encoded {
    #[inline]
    pub(crate) fn new(payload: &[u8], slots: &[Slot], levels: u32, slack: usize) -> Self {
        let size = Self::size(payload.len(), slots.len()) + slack;
        Self::filled(Vec::with_capacity(size), payload, slots, levels, slack)
    }

    #[inline(never)]
    pub(crate) fn spared(spare: &mut Vec<u8>, payload: &[u8], slots: &[Slot], levels: u32) -> Self {
        let least = Self::size(payload.len(), slots.len());
        let block = if (least..=least + least / 8).contains(&spare.capacity()) {
            core::mem::take(spare)
        } else {
            *spare = Vec::new();
            Vec::with_capacity(least)
        };
        let size = block.capacity();
        let block = Self::filled(block, payload, slots, levels, size - least);
        *spare = Vec::with_capacity(size);
        block
    }

    #[inline(always)]
    fn filled(mut v: Vec<u8>, payload: &[u8], slots: &[Slot], levels: u32, slack: usize) -> Self {
        let start = Self::size(0, slots.len());
        v.extend_from_slice(&slot(start as u32, Head::SIZE as u32));
        v.extend_from_slice(&levels.to_le_bytes());
        v.extend_from_slice(&slot(payload.len() as u32, slots.len() as u32));
        v.extend_from_slice(slots.as_flattened());
        v.extend_from_slice(&AFTER_SLOTS);
        v.extend_from_slice(payload);
        if slack != 0 {
            v.resize(v.len() + slack, 0);
        }
        Self(v.into_boxed_slice())
    }

    #[inline(always)]
    pub(crate) fn size(payload: usize, slots: usize) -> usize {
        Head::SIZE + slots * 8 + AFTER_SLOTS.len() + payload
    }

    #[inline(always)]
    pub(crate) fn head(&self) -> Head {
        let Some(head) = self.0.first_chunk::<{ Head::SIZE }>() else {
            return Head::default();
        };
        let mut rest = head.as_slice();
        let places = take_array(&mut rest).unwrap_or_default();
        let levels = take_array(&mut rest).unwrap_or_default();
        let sizes = take_array(&mut rest).unwrap_or_default();
        Head {
            start: slot_length(places) as u32,
            slots: slot_inner(places) as u32,
            levels: u32::from_le_bytes(levels),
            length: slot_length(sizes) as u32,
            count: slot_inner(sizes) as u32,
        }
    }

    #[inline(always)]
    pub(crate) fn set_head(&mut self, h: Head) {
        if let Some(head) = self.0.first_chunk_mut::<{ Head::SIZE }>()
            && let Some((places, rest)) = head.split_first_chunk_mut()
            && let Some((levels, rest)) = rest.split_first_chunk_mut()
            && let Some(sizes) = rest.first_chunk_mut()
        {
            *places = slot(h.start, h.slots);
            *levels = h.levels.to_le_bytes();
            *sizes = slot(h.length, h.count);
        }
    }

    #[inline(always)]
    pub(crate) fn parts(&self) -> (&[u8], &[Slot], u32) {
        let h = self.head();
        let (start, slots) = (h.start as usize, h.slots as usize);
        let (Some(payload), Some(slots)) = (
            self.0.get(start..start + h.length as usize),
            self.0.get(slots..slots + h.count as usize * 8),
        ) else {
            return (&[], &[], 0);
        };
        (payload, slots.as_chunks().0, h.levels)
    }

    #[inline(always)]
    pub(crate) fn is_small_part(&self) -> bool {
        let h = self.head();
        h.is_taken() && h.length as usize <= OPENED
    }

    #[inline(always)]
    pub(crate) fn is_small_and_full(&self) -> bool {
        let h = self.head();
        let end = (h.start + h.length) as usize;
        h.length as usize <= OPENED && end + LEAST_ROOM > self.0.len()
    }

    #[inline(always)]
    pub(crate) fn set_number(&mut self, place: Place, kind: Kind, number: u64, size: usize) {
        let start = self.head().start as usize;
        if let Some(id) = self.0.get_mut(start + place.start) {
            *id = kind.id();
        }
        let number = number.to_be_bytes();
        let number = number.get(8 - size..).unwrap_or_default();
        copy_small(&mut self.0, start + place.value, number);
    }

    pub(crate) fn push(&mut self, entry: &[u8]) -> bool {
        let end = self.head().length as usize - 1;
        self.splice(end..end, 0..0, entry)
    }

    pub(crate) fn replace(&mut self, place: Place, entry: &[u8]) -> bool {
        let slots = place.slot..place.slot + place.slots;
        self.splice(place.start..place.end, slots, entry)
    }

    pub(crate) fn remove(&mut self, place: Place) -> bool {
        self.replace(place, &[])
    }

    fn splice(&mut self, old: Range<usize>, own: Range<usize>, entry: &[u8]) -> bool {
        let mut h = self.head();
        let (payload, all, levels) = self.parts();
        if payload.len() - old.end > MOVED && old.len() != entry.len() {
            return false;
        }
        let bare = bare(all, Kind::Compound);
        let count = bare.len() - own.len();
        let grown = payload.len() + entry.len() - old.len();
        if h.start as usize + grown > self.0.len() {
            if payload.len() > MOVED {
                return false;
            }
            let slack = grown - payload.len() + SLACK + grown / 8;
            *self = Self::new(payload, bare, levels, slack);
            h = self.head();
        } else {
            h.slots += ((all.len() - bare.len()) * 8) as u32;
        }
        let v = &mut self.0;
        let (slots, start) = (h.slots as usize, h.start as usize);
        if h.is_taken() || !own.is_empty() {
            let kept = Head::SIZE + own.start * 8;
            shift(v, slots..slots + own.start * 8, Head::SIZE);
            shift(
                v,
                slots + own.end * 8..slots + (count + own.len()) * 8,
                kept,
            );
            put_slot(v, Head::SIZE + count * 8, AFTER_SLOTS);
        }
        let (from, to) = (start + old.start, start + old.end);
        let end = start + h.length as usize;
        if to == end - 1 {
            if let Some(last) = v.get_mut(from + entry.len()) {
                *last = END_ID;
            }
        } else {
            shift(v, to..end, from + entry.len());
        }
        if let Some(place) = v.get_mut(from..from + entry.len()) {
            copy(place, entry);
        }
        self.set_head(Head {
            start: h.start,
            slots: Head::SIZE as u32,
            levels,
            length: grown as u32,
            count: count as u32,
        });
        true
    }

    #[inline]
    pub(crate) fn append(&mut self, kind: Kind, key: &[u8], number: (u64, usize)) -> bool {
        let h = self.head();
        let (_, slots, _) = self.parts();
        if h.is_taken() || key.len() > 22 || has_table(slots) {
            return false;
        }
        let added = 3 + key.len() + number.1;
        let end = (h.start + h.length) as usize;
        let Some(to) = self.0.get_mut(end - 1..end + added + 8) else {
            return false;
        };
        if let [a, b, c, ..] = to {
            (*a, *b, *c) = (kind.id(), 0, key.len() as u8);
        }
        copy_small(to, 3, key);
        put_word(to, 3 + key.len(), number);
        if let Some(last) = to.get_mut(added) {
            *last = END_ID;
        }
        let length = h.length + added as u32;
        put_slot(&mut self.0, Head::SIZES, slot(length, h.count));
        true
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Short<'t> {
    Number(u64, usize),
    Text(&'t [u8; 23], usize),
}

#[inline(always)]
pub(crate) fn short_entry<'e>(
    entry: &'e mut [u8; 64],
    kind: Kind,
    key: &[u8],
    value: Short<'_>,
) -> &'e [u8] {
    [entry[0], entry[2]] = [kind.id(), key.len() as u8];
    copy_small(entry, 3, key);
    let at = 3 + key.len();
    let size = match value {
        Short::Number(number, size) => {
            put_word(entry, at, (number, size));
            size
        }
        Short::Text(text, length) => {
            put_word(entry, at, (length as u64, 2));
            if let Some(to) = entry.get_mut(at + 2..).and_then(<[u8]>::first_chunk_mut) {
                *to = *text;
            }
            2 + length
        }
    };
    entry.get(..at + size).unwrap_or_default()
}

#[inline(always)]
fn put_word(to: &mut [u8], at: usize, (number, size): (u64, usize)) {
    if let Some(to) = to.get_mut(at..).and_then(|to| to.first_chunk_mut::<8>()) {
        *to = (number << (64 - 8 * size)).to_be_bytes();
    }
}

#[inline(always)]
fn copy_small(to: &mut [u8], at: usize, b: &[u8]) {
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

pub(crate) fn mix(a: u64, b: u64) -> u64 {
    (a ^ b).wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(29)
}

pub(crate) fn digest_bytes(seed: u64, b: &[u8]) -> u64 {
    let (words, tail) = b.as_chunks::<8>();
    let h = words.iter().fold(mix(seed, b.len() as u64), |h, w| {
        mix(h, u64::from_le_bytes(*w))
    });
    tail.iter().fold(h, |h, b| mix(h, u64::from(*b)))
}
