use alloc::borrow::Cow;
use alloc::vec::Vec;
use core::cmp::Ordering;

use crate::big_endian::BigEndian;
use crate::budget::Budget;
use crate::check::{Index, emptied, pass};
use crate::encoded_tag::{EncodedTag, NetworkTag, file_name};
use crate::error::ReadError;
use crate::kind::Kind;
use crate::kind::{
    BYTE_ARRAY_ID, BYTE_ID, COMPOUND_ID, END_ID, INT_ARRAY_ID, INT_ID, LIST_ID, LONG_ARRAY_ID,
    STRING_ID,
};
use crate::number::{positive_zero_f32, positive_zero_f64};
use crate::payload::{
    Encoded, Extent, GROUP, Head, Place, RARE, Slot, VACANT, bare, extent, fixed, indexed_element,
    is_plain_table, is_table_head, key_tag, list_head, root_kind, slot_inner, slot_length,
    table_size, take_array, take_string, text_length,
};
use crate::string::{StrRef, is_malformed, is_rare, put_units, same_text, text_order};

#[derive(Clone, Copy, Debug)]
pub struct TagView<'i, 'a> {
    kind: Kind,
    payload: &'a [u8],
    slots: &'i [Slot],
}

fn indexed<'i, 'a>(
    input: &mut &'a [u8],
    kind: Kind,
    budget: &mut Budget,
    index: &'i mut Index,
) -> Result<TagView<'i, 'a>, ReadError> {
    let rest = pass::<true>(input, kind, 0, budget, index.clear(), |_| {})?;
    let payload = input
        .split_off(..input.len() - rest.len())
        .ok_or(ReadError::UnexpectedEnd)?;
    Ok(TagView {
        kind,
        payload,
        slots: index.slots().get(1..).unwrap_or_default(),
    })
}

impl<'i, 'a> TagView<'i, 'a> {
    pub fn read(
        input: &mut &'a [u8],
        budget: &mut Budget,
        index: &'i mut Index,
    ) -> Result<(NetworkTag<'a>, Self), ReadError> {
        let start = *input;
        let mut rest = start;
        let kind = root_kind(&mut rest)?;
        let view = indexed(&mut rest, kind, budget, index)?;
        let bytes = input
            .split_off(..start.len() - rest.len())
            .ok_or(ReadError::UnexpectedEnd)?;
        Ok((NetworkTag::from_parts(bytes, view.encoded()), view))
    }

    pub fn read_file(
        input: &mut &'a [u8],
        budget: &mut Budget,
        index: &'i mut Index,
    ) -> Result<(StrRef<'a>, Self), ReadError> {
        let mut rest = *input;
        let name = file_name(&mut rest)?;
        let view = indexed(&mut rest, Kind::Compound, budget, index)?;
        *input = rest;
        Ok((name, view))
    }

    pub fn of(
        tag: EncodedTag<'a>,
        budget: &mut Budget,
        index: &'i mut Index,
    ) -> Result<Self, ReadError> {
        indexed(&mut tag.payload(), tag.kind(), budget, index)
    }

    #[inline]
    pub fn encoded(self) -> EncodedTag<'a> {
        EncodedTag::from_parts(self.kind, self.payload)
    }

    #[inline(always)]
    pub fn content(self) -> Content<'i, 'a> {
        let payload = self.payload;
        match self.kind {
            Kind::Byte => Content::Byte(i8::from_be_bytes(number(payload))),
            Kind::Short => Content::Short(i16::from_be_bytes(number(payload))),
            Kind::Int => Content::Int(i32::from_be_bytes(number(payload))),
            Kind::Long => Content::Long(i64::from_be_bytes(number(payload))),
            Kind::Float => Content::Float(positive_zero_f32(f32::from_be_bytes(number(payload)))),
            Kind::Double => Content::Double(positive_zero_f64(f64::from_be_bytes(number(payload)))),
            Kind::String => Content::String(StrRef::new(payload.get(2..).unwrap_or_default())),
            Kind::List => Content::List(ListView(self)),
            Kind::Compound => Content::Compound(CompoundView(self)),
            Kind::ByteArray => Content::ByteArray(elements(payload)),
            Kind::IntArray => Content::IntArray(BigEndian::new(elements(payload))),
            Kind::LongArray => Content::LongArray(BigEndian::new(elements(payload))),
        }
    }

    #[inline]
    pub fn as_compound(self) -> Option<CompoundView<'i, 'a>> {
        matches!(self.kind, Kind::Compound).then_some(CompoundView(self))
    }

    #[inline]
    pub fn as_list(self) -> Option<ListView<'i, 'a>> {
        matches!(self.kind, Kind::List).then_some(ListView(self))
    }

    #[inline]
    pub fn as_str(self) -> Option<StrRef<'a>> {
        self.encoded().as_str()
    }
}

#[inline]
fn number<const N: usize>(mut payload: &[u8]) -> [u8; N] {
    take_array(&mut payload).unwrap_or([0; N])
}

#[inline]
fn elements(payload: &[u8]) -> &[u8] {
    payload.get(4..).unwrap_or_default()
}

#[derive(Clone, Copy, Debug)]
pub enum Content<'i, 'a> {
    Byte(i8),
    Short(i16),
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
    String(StrRef<'a>),
    List(ListView<'i, 'a>),
    Compound(CompoundView<'i, 'a>),
    ByteArray(&'a [u8]),
    IntArray(BigEndian<'a, 4>),
    LongArray(BigEndian<'a, 8>),
}

#[derive(Clone, Copy)]
struct Children<'i, 'a> {
    rest: &'a [u8],
    slots: &'i [Slot],
}

impl<'i, 'a> Children<'i, 'a> {
    #[inline]
    fn of(container: TagView<'i, 'a>, rest: &'a [u8]) -> Self {
        Self {
            rest,
            slots: bare(container.slots, container.kind),
        }
    }

    #[inline(always)]
    fn value(&mut self, kind: Kind) -> Option<TagView<'i, 'a>> {
        let (length, slots) = match extent(kind, self.rest)? {
            Extent::Indexed => {
                let (&first, inside) = self.slots.split_first()?;
                let (own, after) = inside.split_at_checked(slot_inner(first))?;
                self.slots = after;
                (slot_length(first), own)
            }
            Extent::Bytes(length) => (length, <&[Slot]>::default()),
        };
        Some(TagView {
            kind,
            payload: self.rest.split_off(..length)?,
            slots,
        })
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Entry<'i, 'a> {
    key: StrRef<'a>,
    value: TagView<'i, 'a>,
}

impl<'i, 'a> Entry<'i, 'a> {
    #[inline]
    pub fn key(self) -> StrRef<'a> {
        self.key
    }

    #[inline]
    pub fn value(self) -> TagView<'i, 'a> {
        self.value
    }
}

#[derive(Clone, Copy, Debug)]
pub struct CompoundView<'i, 'a>(TagView<'i, 'a>);

impl<'i, 'a> CompoundView<'i, 'a> {
    #[inline]
    pub fn is_empty(self) -> bool {
        self.0.payload.len() <= 1
    }

    pub fn get(self, key: &str) -> Option<TagView<'i, 'a>> {
        let mut found = None;
        for entry in self.entries() {
            if entry.key == *key {
                found = Some(entry.value);
            }
        }
        found
    }

    #[inline]
    pub fn entries(self) -> impl Iterator<Item = Entry<'i, 'a>> {
        self.walk()
    }

    #[inline]
    fn walk(self) -> Entries<'i, 'a> {
        Entries(Children::of(self.0, self.0.payload))
    }
}

#[derive(Clone)]
struct Entries<'i, 'a>(Children<'i, 'a>);

impl<'i, 'a> Iterator for Entries<'i, 'a> {
    type Item = Entry<'i, 'a>;

    #[inline(always)]
    fn next(&mut self) -> Option<Self::Item> {
        let &[id, high, low, ref rest @ ..] = self.0.rest else {
            return None;
        };
        self.0.rest = rest;
        let key = self.0.rest.split_off(..text_length(high, low))?;
        let value = self.0.value(Kind::from_id(id)?)?;
        Some(Entry {
            key: StrRef::new(key),
            value,
        })
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        let left = self.clone().count();
        (left, Some(left))
    }
}

impl ExactSizeIterator for Entries<'_, '_> {}

#[derive(Clone, Copy, Debug)]
pub struct ListView<'i, 'a>(TagView<'i, 'a>);

impl<'i, 'a> ListView<'i, 'a> {
    #[inline]
    pub fn len(self) -> usize {
        list_head(&mut { self.0.payload })
            .and_then(|(_, length)| usize::try_from(length).ok())
            .unwrap_or_default()
    }

    #[inline]
    pub fn is_empty(self) -> bool {
        self.len() == 0
    }

    #[inline]
    pub fn iter(self) -> impl ExactSizeIterator<Item = TagView<'i, 'a>> {
        self.walk()
    }

    #[inline]
    fn walk(self) -> Walk<'i, 'a> {
        let mut rest = self.0.payload;
        let (element, length) = list_head(&mut rest).unwrap_or_default();
        let (kind, left) = match Kind::from_id(element) {
            Some(kind) => (kind, usize::try_from(length).unwrap_or_default()),
            None => (Kind::Byte, 0),
        };
        Walk {
            left,
            kind,
            children: Children::of(self.0, rest),
        }
    }
}

struct Walk<'i, 'a> {
    kind: Kind,
    left: usize,
    children: Children<'i, 'a>,
}

impl<'i, 'a> Iterator for Walk<'i, 'a> {
    type Item = TagView<'i, 'a>;

    #[inline(always)]
    fn next(&mut self) -> Option<Self::Item> {
        self.left = self.left.checked_sub(1)?;
        self.children.value(self.kind).map(unwrapped)
    }

    #[inline]
    fn last(mut self) -> Option<Self::Item> {
        let mut last = None;
        for _ in 0..self.left {
            last = Some(self.children.value(self.kind)?);
        }
        last.map(unwrapped)
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.left, Some(self.left))
    }
}

impl ExactSizeIterator for Walk<'_, '_> {}

#[inline(always)]
pub(crate) fn unwrapped<'i, 'a>(element: TagView<'i, 'a>) -> TagView<'i, 'a> {
    match element.kind {
        Kind::Compound if matches!(element.payload, [_, 0, 0, ..]) => {
            wrapped_value(CompoundView(element)).unwrap_or(element)
        }
        _ => element,
    }
}

fn wrapped_value<'i, 'a>(compound: CompoundView<'i, 'a>) -> Option<TagView<'i, 'a>> {
    let mut value = None;
    for entry in compound.entries() {
        if !entry.key.as_bytes().is_empty() {
            return None;
        }
        value = Some(entry.value);
    }
    value
}

#[inline(always)]
pub(crate) fn view_of<'i, 'a>(kind: Kind, payload: &'a [u8], slots: &'i [Slot]) -> TagView<'i, 'a> {
    TagView {
        kind,
        payload,
        slots,
    }
}

impl<'i, 'a> TagView<'i, 'a> {
    #[inline(always)]
    pub(crate) fn parts(self) -> (Kind, &'a [u8], &'i [Slot]) {
        (self.kind, self.payload, self.slots)
    }
}

impl<'i, 'a> ListView<'i, 'a> {
    pub(crate) fn raw(self) -> impl Iterator<Item = TagView<'i, 'a>> {
        let mut rest = self.0.payload;
        let (element, length) = list_head(&mut rest).unwrap_or_default();
        let mut children = Children::of(self.0, rest);
        let kind = Kind::from_id(element).unwrap_or(Kind::Byte);
        (0..length).map_while(move |_| children.value(kind))
    }
}
#[inline(always)]
fn same_bytes(a: &[u8], b: &[u8]) -> bool {
    let n = b.len();
    if n < 8 {
        return same_short(a, b);
    }
    if n > 16 {
        return same_long(a, b);
    }
    let (Some(c), Some(d), Some(e), Some(f)) = (
        a.first_chunk::<8>(),
        b.first_chunk::<8>(),
        a.last_chunk::<8>(),
        b.last_chunk::<8>(),
    ) else {
        return false;
    };
    let word = |b: &[u8; 8]| u64::from_le_bytes(*b);
    (word(c) ^ word(d)) | (word(e) ^ word(f)) == 0
}

#[inline(always)]
fn same_short(a: &[u8], b: &[u8]) -> bool {
    if b.len() >= 4 {
        return a.first_chunk::<4>() == b.first_chunk() && a.last_chunk::<4>() == b.last_chunk();
    }
    a.first() == b.first() && a.last() == b.last() && a.get(1) == b.get(1)
}

#[inline(always)]
fn same_long(a: &[u8], b: &[u8]) -> bool {
    if b.len() > 32 {
        return a == b;
    }
    a.first_chunk::<16>() == b.first_chunk() && a.last_chunk::<16>() == b.last_chunk()
}

#[inline(always)]
fn size_of_value(
    id: u8,
    payload: &[u8],
    at: usize,
    slots: &[Slot],
    slot: usize,
) -> Option<(usize, usize)> {
    if id == INT_ID {
        return Some((4, 0));
    }
    let child = || {
        slots
            .get(slot)
            .map(|s| (slot_length(*s), 1 + slot_inner(*s)))
    };
    if id == STRING_ID {
        let b = payload.get(at..at + 2)?.first_chunk::<2>()?;
        return Some((2 + text_length(b[0], b[1]), 0));
    }
    if id == COMPOUND_ID {
        return child();
    }
    if id == LIST_ID && payload.get(at).is_some_and(|b| *b == COMPOUND_ID) {
        return child();
    }
    let size = fixed(id);
    if size != 0 {
        return Some((size, 0));
    }
    let b = payload.get(at..at + 5)?.first_chunk::<5>()?;
    if id == LIST_ID {
        let count = u32::from_be_bytes([b[1], b[2], b[3], b[4]]) as usize;
        let size = fixed(b[0]);
        return if size != 0 || count == 0 {
            Some((5 + count * size, 0))
        } else {
            child()
        };
    }
    let count = u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize;
    Some((
        4 + (count
            << match id {
                BYTE_ARRAY_ID => 0,
                INT_ARRAY_ID => 2,
                _ => 3,
            }),
        0,
    ))
}

#[inline(always)]
pub(crate) fn place_at(
    payload: &[u8],
    slots: &[Slot],
    (start, slot): (usize, usize),
    key: usize,
) -> Option<Place> {
    let id = *payload.get(start)?;
    let value = start + 3 + key;
    let (size, own) = size_of_value(id, payload, value, slots, slot)?;
    Some(Place {
        id,
        start,
        value,
        end: value + size,
        slot,
        slots: own,
    })
}

#[inline(always)]
pub(crate) fn place_of(block: &Encoded, key: &[u8]) -> Option<Place> {
    let container = Container::of(block);
    let child = container.find_bytes(key)?;
    let (payload, slots, _) = block.parts();
    let bare = bare(slots, Kind::Compound);
    let table = (slots.len() - bare.len()) * 8;
    let slot = child.slot.checked_sub(container.slots + table)? / 8;
    let start = child.value - container.payload - 3 - key.len();
    place_at(payload, bare, (start, slot), key.len())
}

impl<'i, 'a> TagView<'i, 'a> {
    #[inline(always)]
    pub(crate) fn at(self, slots: &'i [Slot], place: Place, kind: Kind) -> Option<TagView<'i, 'a>> {
        let end = place.slot + place.slots;
        Some(TagView {
            kind,
            payload: self.payload.get(place.value..place.end)?,
            slots: slots.get((place.slot + 1).min(end)..end)?,
        })
    }
    #[inline(always)]
    pub(crate) fn element(self, index: usize) -> Option<(Place, TagView<'i, 'a>)> {
        let (head, rest) = self.payload.split_first_chunk::<5>()?;
        let &[id, a, b, c, d] = head;
        let count = u32::from_be_bytes([a, b, c, d]) as usize;
        let kind = Kind::from_id(id)?;
        if index >= count {
            return None;
        }
        let bare = bare(self.slots, self.kind);
        let (start, slot, size, own);
        let flat = fixed(id);
        if flat != 0 {
            (start, slot, size, own) = (5 + index * flat, 0, flat, 0);
        } else if bare.len() != self.slots.len() {
            (start, slot) = indexed_element(self.slots, index)?;
            let s = *bare.get(slot)?;
            (size, own) = (slot_length(s), 1 + slot_inner(s));
        } else if matches!(kind, Kind::Compound) {
            let (mut at, mut next) = (5, 0);
            for _ in 0..index {
                let s = *bare.get(next)?;
                at += slot_length(s);
                next += 1 + slot_inner(s);
            }
            let s = *bare.get(next)?;
            (start, slot, size, own) = (at, next, slot_length(s), 1 + slot_inner(s));
        } else {
            let mut children = Children::of(self, rest);
            for _ in 0..index {
                children.value(kind)?;
            }
            start = self.payload.len() - children.rest.len();
            slot = bare.len() - children.slots.len();
            size = children.value(kind)?.payload.len();
            own = bare.len() - children.slots.len() - slot;
        }
        let place = Place {
            id,
            start,
            value: start,
            end: start + size,
            slot,
            slots: own,
        };
        Some((place, self.at(bare, place, kind)?))
    }
}

pub(crate) fn wire_key(key: &str) -> Cow<'_, [u8]> {
    if !is_rare(key.as_bytes()) {
        return key.as_bytes().into();
    }
    let mut units = Vec::with_capacity(key.len() * 2);
    put_units(&mut units, key);
    units.into()
}

pub(crate) fn is_wrapper(v: TagView<'_, '_>) -> bool {
    matches!(v.encoded().payload(), [_, 0, 0, ..])
        && v.as_compound()
            .is_some_and(|c| c.entries().nth(1).is_none())
}

#[cold]
pub(crate) fn canonical_lists(v: TagView<'_, '_>) -> bool {
    let mut pending = alloc::vec![v];
    while let Some(v) = pending.pop() {
        match v.content() {
            Content::Compound(c) => {
                pending.extend(c.entries().map(crate::Entry::value).filter(holds));
            }
            Content::List(l) => {
                let first = l.iter().next().map(|v| v.encoded().kind());
                let mixed = l.iter().any(|v| Some(v.encoded().kind()) != first);
                for (raw, v) in l.raw().zip(l.iter()) {
                    let wrapped = raw.encoded().payload().len() != v.encoded().payload().len();
                    if wrapped != ((mixed && v.encoded().kind() != Kind::Compound) || is_wrapper(v))
                    {
                        return false;
                    }
                    if holds(&v) {
                        pending.push(v);
                    }
                }
            }
            _ => {}
        }
    }
    true
}

fn holds(v: &TagView<'_, '_>) -> bool {
    matches!(v.encoded().kind(), Kind::List | Kind::Compound)
}

#[derive(Clone, Copy)]
pub(crate) struct Container<'t> {
    block: &'t [u8],
    payload: usize,
    slots: usize,
}

#[derive(Clone, Copy)]
pub(crate) struct Child {
    pub id: u8,
    pub value: usize,
    pub slot: usize,
}

#[inline(always)]
fn bytes_at<const N: usize>(block: &[u8], at: usize) -> Option<&[u8; N]> {
    let at = at as u32 as usize;
    block.get(at..at + N)?.first_chunk()
}

#[inline(always)]
fn key_length(head: u32) -> usize {
    ((head >> 8) as u16).swap_bytes().into()
}

impl<'t> Container<'t> {
    #[inline(always)]
    pub(crate) fn of(block: &'t Encoded) -> Self {
        match block.0.first_chunk() {
            Some(places) if slot_inner(*places) == Head::SIZE => Self {
                block: &block.0,
                payload: slot_length(*places),
                slots: Head::SIZE,
            },
            _ => Self::of_taken(block),
        }
    }

    #[cold]
    #[inline(never)]
    fn of_taken(block: &'t Encoded) -> Self {
        Self::part(block, block.head())
    }

    pub(crate) fn part(block: &'t Encoded, head: Head) -> Self {
        Self {
            block: &block.0,
            payload: head.start as usize,
            slots: head.slots as usize,
        }
    }

    #[inline(always)]
    pub(crate) fn inside(self, child: Child) -> Self {
        Self {
            block: self.block,
            payload: child.value,
            slots: child.slot + 8,
        }
    }

    #[inline]
    pub(crate) fn levels(self, kind: Kind, enough: u32) -> u32 {
        match bytes_at(self.block, 8).map(|levels| u32::from_le_bytes(*levels) & !RARE) {
            Some(most) if most <= enough => most,
            _ => self.view(kind).encoded().levels(),
        }
    }

    pub(crate) fn view(self, kind: Kind) -> TagView<'t, 't> {
        self.sized_view(kind).unwrap_or(TagView {
            kind,
            payload: &[],
            slots: &[],
        })
    }

    fn sized_view(self, kind: Kind) -> Option<TagView<'t, 't>> {
        let own = Child {
            id: kind.id(),
            value: self.payload,
            slot: self.slots.checked_sub(8)?,
        };
        let next = self.after(own)?;
        let slots = self.block.get(self.slots..next.slot.max(self.slots))?;
        Some(TagView {
            kind,
            payload: self.block.get(self.payload..next.value)?,
            slots: slots.as_chunks().0,
        })
    }

    #[inline(always)]
    pub(crate) fn find(self, key: &str) -> Option<Child> {
        let child = self.find_bytes(key.as_bytes());
        if child.is_some() {
            return child;
        }
        find_rare(self.block, self.payload, self.slots, key)
    }

    #[inline(always)]
    fn has_table(self) -> bool {
        bytes_at(self.block, self.slots).is_some_and(|slot| is_table_head(*slot))
    }

    #[inline(always)]
    fn find_bytes(self, key: &[u8]) -> Option<Child> {
        if self.has_table() {
            self.in_table(key)
        } else {
            self.in_order(key)
        }
    }

    #[inline(always)]
    fn child_at(self, entry: usize, slot: usize, key: &[u8]) -> Option<Child> {
        let entry = entry as u32 as usize;
        if key.len() > usize::from(u16::MAX) {
            return None;
        }
        let value = entry + 3 + key.len();
        let (&[id, high, low], stored) = self.block.get(entry..value)?.split_first_chunk()?;
        let length = usize::from(u16::from_be_bytes([high, low]));
        (length == key.len() && same_bytes(stored, key)).then_some(Child { id, value, slot })
    }

    #[inline(always)]
    fn in_table(self, key: &[u8]) -> Option<Child> {
        let want = key_tag(key);
        let mut group = self.slots;
        loop {
            let tags = bytes_at::<8>(self.block, group)?;
            if let Some(lane) = tags.iter().position(|tag| *tag == want) {
                let child = self.in_lane(group, lane, key);
                if child.is_some() {
                    return child;
                }
                return in_table_from(self.block, self.payload, self.slots, key);
            }
            if tags.last() == Some(&VACANT) {
                return None;
            }
            group += 8 * GROUP;
        }
    }

    #[inline(always)]
    fn in_lane(self, group: usize, lane: usize, key: &[u8]) -> Option<Child> {
        let entry = *bytes_at(self.block, group + 8 + 8 * lane)?;
        self.child_at(
            self.payload + slot_length(entry),
            self.slots + 8 * slot_inner(entry),
            key,
        )
    }

    #[inline(always)]
    fn in_order(self, key: &[u8]) -> Option<Child> {
        let Some(first) = key.first() else {
            return in_order_from(self.block, self.payload, self.slots, key);
        };
        let want = u32::from((key.len() as u16).swap_bytes()) | u32::from(*first) << 16;
        let (mut at, mut slot) = (self.payload, self.slots);
        loop {
            let head = u32::from_le_bytes(*bytes_at(self.block, at)?);
            if head >> 8 == want {
                if head as u8 == END_ID {
                    return None;
                }
                let child = self.child_at(at, slot, key);
                if child.is_some() {
                    return child;
                }
                return in_order_from(self.block, at, slot, key);
            }
            let next = self.after_entry(head, at, slot)?;
            (at, slot) = (next.value, next.slot);
        }
    }

    #[inline(always)]
    fn after_entry(self, head: u32, at: usize, slot: usize) -> Option<Child> {
        let id = head as u8;
        if head & 0xFF00 != 0 {
            let value = at + 3 + key_length(head);
            return self.after(Child { id, value, slot });
        }
        let value = at + 3 + usize::from((head >> 16) as u8);
        if id == INT_ID {
            let value = value + 4;
            return Some(Child { id, value, slot });
        }
        if id == STRING_ID {
            let [high, low] = *bytes_at(self.block, value)?;
            if high == 0 {
                let value = value + 2 + usize::from(low);
                return Some(Child { id, value, slot });
            }
        }
        self.after(Child { id, value, slot })
    }

    #[inline(always)]
    pub(crate) fn after(self, child: Child) -> Option<Child> {
        let Child { id, value, slot } = child;
        let flat = |size: usize| {
            let value = value + size;
            Some(Child { id, value, slot })
        };
        if id == INT_ID {
            return flat(4);
        }
        if id == STRING_ID {
            return flat(2 + usize::from(u16::from_be_bytes(*bytes_at(self.block, value)?)));
        }
        if id == COMPOUND_ID {
            return self.after_container(child);
        }
        let fixed = fixed(id);
        if fixed != 0 {
            return flat(fixed);
        }
        let count = |at| Some(u32::from_be_bytes(*bytes_at(self.block, at)?) as usize);
        match id {
            BYTE_ARRAY_ID => flat(4 + count(value)?),
            INT_ARRAY_ID => flat(4 + 4 * count(value)?),
            LONG_ARRAY_ID => flat(4 + 8 * count(value)?),
            LIST_ID => self.after_list(child),
            _ => None,
        }
    }

    #[inline(always)]
    pub(crate) fn after_container(self, child: Child) -> Option<Child> {
        let own = *bytes_at(self.block, child.slot)?;
        Some(Child {
            id: child.id,
            value: child.value + slot_length(own),
            slot: child.slot + 8 + 8 * slot_inner(own),
        })
    }

    #[inline(always)]
    pub(crate) fn after_list(self, child: Child) -> Option<Child> {
        let &[element, a, b, c, d] = bytes_at(self.block, child.value)?;
        if element >= BYTE_ARRAY_ID {
            return self.after_container(child);
        }
        let count = u32::from_be_bytes([a, b, c, d]) as usize;
        Some(Child {
            value: child.value + 5 + fixed(element) * count,
            ..child
        })
    }

    #[inline(always)]
    pub(crate) fn take<const N: usize>(self, child: &mut Child) -> Option<[u8; N]> {
        let bytes = *bytes_at(self.block, child.value)?;
        child.value += N;
        Some(bytes)
    }

    #[inline(always)]
    pub(crate) fn take_text(self, child: &mut Child) -> Option<&'t [u8]> {
        let length = u16::from_be_bytes(self.take(child)?);
        self.take_slice(child, length.into())
    }

    #[inline(always)]
    pub(crate) fn take_array(self, child: &mut Child, size: usize) -> Option<&'t [u8]> {
        let count = u32::from_be_bytes(self.take(child)?) as usize;
        self.take_slice(child, count * size)
    }

    #[inline(always)]
    fn take_slice(self, child: &mut Child, length: usize) -> Option<&'t [u8]> {
        let start = child.value;
        child.value += length;
        self.block.get(start..child.value)
    }

    #[inline]
    pub(crate) fn list_length(self) -> usize {
        bytes_at(self.block, self.payload + 1).map_or(0, |b| u32::from_be_bytes(*b) as usize)
    }

    #[inline(always)]
    pub(crate) fn plain_element(self, index: usize) -> Option<Self> {
        if bytes_at(self.block, self.payload)? != &[COMPOUND_ID] {
            return None;
        }
        let head = *bytes_at(self.block, self.slots)?;
        if !is_plain_table(head) || index >= slot_length(head) {
            return None;
        }
        let entry = *bytes_at(self.block, self.slots + 8 + 8 * index)?;
        Some(Self {
            block: self.block,
            payload: self.payload + slot_length(entry),
            slots: self.slots + 8 + 8 * slot_inner(entry),
        })
    }

    pub(crate) fn element(self, index: usize) -> Option<Child> {
        let mut elements = self.elements();
        if index >= elements.left {
            return None;
        }
        let id = elements.next.id;
        let fixed = fixed(id);
        if fixed != 0 {
            return Some(Child {
                value: elements.next.value + fixed * index,
                ..elements.next
            });
        }
        if id == COMPOUND_ID && self.has_table() {
            let entry = *bytes_at(self.block, self.slots + 8 + 8 * index)?;
            return Some(self.unwrapped(Child {
                id,
                value: self.payload + slot_length(entry),
                slot: self.slots + 8 * slot_inner(entry),
            }));
        }
        for _ in 0..index {
            elements.next = self.after(elements.next)?;
        }
        Some(self.unwrapped(elements.next))
    }

    #[inline(always)]
    pub(crate) fn is_wrapper(self, compound: Child) -> bool {
        matches!(
            bytes_at(self.block, compound.value),
            Some([BYTE_ID..=LONG_ARRAY_ID, 0, 0])
        )
    }

    #[inline(always)]
    fn unwrapped(self, child: Child) -> Child {
        if child.id == COMPOUND_ID && self.is_wrapper(child) {
            return self.wrapped(child);
        }
        child
    }

    #[inline(never)]
    pub(crate) fn wrapped(self, child: Child) -> Child {
        let mut members = self.inside(child).members();
        let Some((_, value)) = members.head() else {
            return child;
        };
        match self.after(value) {
            Some(next) if bytes_at(self.block, next.value) == Some(&[END_ID]) => value,
            _ => child,
        }
    }

    #[inline]
    fn first_slot(self, kind: Kind) -> usize {
        let slots = self.block.get(self.slots..).unwrap_or_default().as_chunks();
        self.slots + 8 * table_size(slots.0, kind)
    }

    #[inline]
    pub(crate) fn members(self) -> Members<'t> {
        Members {
            container: self,
            next: Child {
                id: END_ID,
                value: self.payload,
                slot: self.first_slot(Kind::Compound),
            },
        }
    }

    #[inline]
    pub(crate) fn elements(self) -> Elements<'t> {
        let id = bytes_at(self.block, self.payload).map_or(END_ID, |[id]| *id);
        let slot = if id >= BYTE_ARRAY_ID {
            self.first_slot(Kind::List)
        } else {
            self.slots
        };
        Elements {
            container: self,
            left: self.list_length(),
            next: Child {
                id,
                value: self.payload + 5,
                slot,
            },
        }
    }
}

#[inline(never)]
fn find_rare(block: &[u8], payload: usize, slots: usize, key: &str) -> Option<Child> {
    if !is_rare(key.as_bytes()) {
        return None;
    }
    let container = Container {
        block,
        payload,
        slots,
    };
    container.find_bytes(&wire_key(key))
}

#[inline(never)]
fn in_table_from(block: &[u8], payload: usize, slots: usize, key: &[u8]) -> Option<Child> {
    let container = Container {
        block,
        payload,
        slots,
    };
    let want = key_tag(key);
    let mut group = slots;
    loop {
        let tags = bytes_at::<8>(block, group)?;
        let mut lanes = tags.iter().enumerate().filter(|(_, tag)| **tag == want);
        let child = lanes.find_map(|(lane, _)| container.in_lane(group, lane, key));
        if child.is_some() {
            return child;
        }
        if tags.last() == Some(&VACANT) {
            return None;
        }
        group += 8 * GROUP;
    }
}

#[inline(never)]
fn in_order_from(block: &[u8], payload: usize, slots: usize, key: &[u8]) -> Option<Child> {
    let container = Container {
        block,
        payload,
        slots,
    };
    let (mut at, mut slot) = (payload, slots);
    loop {
        let head = u32::from_le_bytes(*bytes_at(block, at)?);
        if head as u8 == END_ID {
            return None;
        }
        let child = container.child_at(at, slot, key);
        if child.is_some() {
            return child;
        }
        let next = container.after_entry(head, at, slot)?;
        (at, slot) = (next.value, next.slot);
    }
}

#[derive(Clone)]
pub(crate) struct Members<'t> {
    pub container: Container<'t>,
    pub next: Child,
}

impl<'t> Members<'t> {
    #[inline(always)]
    pub(crate) fn head(&mut self) -> Option<(&'t [u8], Child)> {
        let block = self.container.block;
        let [id, high, low] = *bytes_at(block, self.next.value)?;
        if id == END_ID {
            return None;
        }
        let start = self.next.value + 3;
        let value = start + text_length(high, low);
        let slot = self.next.slot;
        Some((block.get(start..value)?, Child { id, value, slot }))
    }

    #[inline]
    pub(crate) fn count(mut self) -> usize {
        let mut count = 0;
        while let Some((_, child)) = self.head()
            && let Some(next) = self.container.after(child)
        {
            self.next = next;
            count += 1;
        }
        count
    }
}

pub(crate) struct Elements<'t> {
    pub container: Container<'t>,
    pub left: usize,
    pub next: Child,
}

#[derive(Debug, Default)]
pub struct Compare {
    left: Index,
    right: Index,
    keys: Vec<SortedKey>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Side {
    Left,
    Right,
}

#[derive(Clone, Copy, Debug)]
struct SortedKey {
    start: u32,
    slot: u32,
    side: Side,
    malformed: bool,
}

pub fn same_value(left: EncodedTag<'_>, right: EncodedTag<'_>, compare: &mut Compare) -> bool {
    if left.kind() != right.kind() {
        return false;
    }
    left.payload() == right.payload()
        || same_by_position(left.kind(), &mut { left.payload() }, &mut {
            right.payload()
        })
        || compare.same(left, right)
}

fn same_by_position(kind: Kind, left: &mut &[u8], right: &mut &[u8]) -> bool {
    match kind {
        Kind::Compound => same_entries_by_position(left, right),
        Kind::List => {
            let (Some((element, count)), Some((other, others))) =
                (list_head(left), list_head(right))
            else {
                return false;
            };
            if count != others || count > 0 && element != other {
                return false;
            }
            Kind::from_id(element)
                .is_none_or(|kind| (0..count).all(|_| same_by_position(kind, left, right)))
        }
        _ => {
            let (Some(Extent::Bytes(size)), Some(Extent::Bytes(other))) =
                (extent(kind, left), extent(kind, right))
            else {
                return false;
            };
            match (left.split_off(..size), right.split_off(..other)) {
                (Some(left), Some(right)) => same_scalar(kind, left, right),
                _ => false,
            }
        }
    }
}

fn same_entries_by_position(left: &mut &[u8], right: &mut &[u8]) -> bool {
    loop {
        let (Some([id]), Some([other])) = (take_array(left), take_array(right)) else {
            return false;
        };
        if id != other {
            return false;
        }
        let Some(kind) = Kind::from_id(id) else {
            return true;
        };
        let (Some(key), Some(other)) = (take_string(left), take_string(right)) else {
            return false;
        };
        if !same_text(key, other) || !same_by_position(kind, left, right) {
            return false;
        }
    }
}

fn same_number(left: f64, right: f64) -> bool {
    left == right || left.is_nan() && right.is_nan()
}

fn same_scalar(kind: Kind, left: &[u8], right: &[u8]) -> bool {
    if left == right {
        return true;
    }
    match kind {
        Kind::Float => same_number(
            f32::from_be_bytes(number(left)).into(),
            f32::from_be_bytes(number(right)).into(),
        ),
        Kind::Double => same_number(
            f64::from_be_bytes(number(left)),
            f64::from_be_bytes(number(right)),
        ),
        Kind::String => same_text(
            left.get(2..).unwrap_or_default(),
            right.get(2..).unwrap_or_default(),
        ),
        _ => false,
    }
}

impl Compare {
    #[inline(never)]
    fn same(&mut self, left: EncodedTag<'_>, right: EncodedTag<'_>) -> bool {
        emptied(&mut self.keys);
        let (Ok(left), Ok(right)) = (
            TagView::of(left, &mut Budget::unlimited(), &mut self.left),
            TagView::of(right, &mut Budget::unlimited(), &mut self.right),
        ) else {
            return false;
        };
        same_views(left, right, &mut self.keys)
    }
}

fn same_views(left: TagView<'_, '_>, right: TagView<'_, '_>, keys: &mut Vec<SortedKey>) -> bool {
    match (left.content(), right.content()) {
        (Content::Compound(_), Content::Compound(_)) => {
            same_compounds(left, right, keys).unwrap_or_default()
        }
        (Content::List(left), Content::List(right)) => {
            left.len() == right.len()
                && left
                    .iter()
                    .zip(right.iter())
                    .all(|(left, right)| same_views(left, right, keys))
        }
        _ => left.kind == right.kind && same_scalar(left.kind, left.payload, right.payload),
    }
}

fn same_compounds(
    left: TagView<'_, '_>,
    right: TagView<'_, '_>,
    keys: &mut Vec<SortedKey>,
) -> Option<bool> {
    let side = |side| match side {
        Side::Left => left,
        Side::Right => right,
    };
    let order = |a: &SortedKey, b: &SortedKey| a.compare(side(a.side), b, side(b.side));
    let from = keys.len();
    left.push_keys(Side::Left, keys)?;
    right.push_keys(Side::Right, keys)?;
    keys.get_mut(from..)?.sort_unstable_by(|a, b| {
        order(a, b)
            .then(a.side.cmp(&b.side))
            .then(a.start.cmp(&b.start))
    });
    let mut next = from;
    while let Some(&first) = keys.get(next) {
        let mut last = [None; 2];
        while let Some(key) = keys.get(next).filter(|key| order(&first, key).is_eq()) {
            let [on_left, on_right] = &mut last;
            match key.side {
                Side::Left => *on_left = Some(*key),
                Side::Right => *on_right = Some(*key),
            }
            next += 1;
        }
        let [Some(on_left), Some(on_right)] = last else {
            return Some(false);
        };
        if !same_views(on_left.value(left)?, on_right.value(right)?, keys) {
            return Some(false);
        }
    }
    keys.truncate(from);
    Some(true)
}

impl<'a> TagView<'_, 'a> {
    fn entry_at(self, start: usize, slot: usize) -> Option<(&'a [u8], Place)> {
        let mut rest = self.payload.get(start.checked_add(1)?..)?;
        let key = take_string(&mut rest)?;
        let slots = bare(self.slots, self.kind);
        Some((
            key,
            place_at(self.payload, slots, (start, slot), key.len())?,
        ))
    }

    fn push_keys(self, side: Side, keys: &mut Vec<SortedKey>) -> Option<()> {
        let (mut start, mut slot) = (0, 0);
        while *self.payload.get(start)? != END_ID {
            let (key, place) = self.entry_at(start, slot)?;
            keys.push(SortedKey {
                start: u32::try_from(start).ok()?,
                slot: u32::try_from(slot).ok()?,
                side,
                malformed: is_malformed(key),
            });
            start = place.end;
            slot += place.slots;
        }
        Some(())
    }
}

impl SortedKey {
    fn bytes<'a>(&self, compound: TagView<'_, 'a>) -> &'a [u8] {
        let mut rest = compound
            .payload
            .get(self.start as usize + 1..)
            .unwrap_or_default();
        take_string(&mut rest).unwrap_or_default()
    }

    fn compare(&self, own: TagView<'_, '_>, other: &Self, others: TagView<'_, '_>) -> Ordering {
        let (left, right) = (self.bytes(own), other.bytes(others));
        self.malformed.cmp(&other.malformed).then_with(|| {
            if self.malformed {
                left.cmp(right)
            } else {
                text_order(left, right)
            }
        })
    }

    fn value<'i, 'a>(&self, compound: TagView<'i, 'a>) -> Option<TagView<'i, 'a>> {
        let (_, place) = compound.entry_at(self.start as usize, self.slot as usize)?;
        let slots = bare(compound.slots, compound.kind);
        compound.at(slots, place, Kind::from_id(place.id)?)
    }
}
