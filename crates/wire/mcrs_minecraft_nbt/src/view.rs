use alloc::borrow::Cow;
use alloc::vec::Vec;

use crate::big_endian::BigEndian;
use crate::budget::Budget;
use crate::check::{Index, key_tag, pass};
use crate::encoded_tag::{EncodedTag, NetworkTag, file_name};
use crate::error::ReadError;
use crate::kind::Kind;
use crate::kind::{BYTE_ARRAY_ID, COMPOUND_ID, INT_ARRAY_ID, INT_ID, LIST_ID, STRING_ID};
use crate::number::{positive_zero_f32, positive_zero_f64};
use crate::payload::{
    Encoded, Extent, FLAT, Slot, bare, extent, fixed, list_head, root_kind, slot_inner,
    slot_length, split, step, table, take_array, take_string, text_length,
};
use crate::string::{StrRef, is_rare, put_units};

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
            slots: bare(container.slots),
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

    #[inline(always)]
    fn content(&mut self, kind: Kind) -> Option<Content<'i, 'a>> {
        let rest = &mut self.rest;
        Some(match kind {
            Kind::Byte => Content::Byte(i8::from_be_bytes(take_array(rest)?)),
            Kind::Short => Content::Short(i16::from_be_bytes(take_array(rest)?)),
            Kind::Int => Content::Int(i32::from_be_bytes(take_array(rest)?)),
            Kind::Long => Content::Long(i64::from_be_bytes(take_array(rest)?)),
            Kind::Float => Content::Float(positive_zero_f32(f32::from_be_bytes(take_array(rest)?))),
            Kind::Double => {
                Content::Double(positive_zero_f64(f64::from_be_bytes(take_array(rest)?)))
            }
            Kind::String => Content::String(StrRef::new(take_string(rest)?)),
            Kind::ByteArray | Kind::IntArray | Kind::LongArray => self.value(kind)?.content(),
            Kind::List => Content::List(ListView(self.value(kind)?)),
            Kind::Compound => Content::Compound(CompoundView(self.value(kind)?)),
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
    #[inline(always)]
    pub(crate) fn view(self) -> TagView<'i, 'a> {
        self.0
    }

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
    pub(crate) fn walk(self) -> Entries<'i, 'a> {
        Entries(Children::of(self.0, self.0.payload))
    }
}

#[derive(Clone)]
pub(crate) struct Entries<'i, 'a>(Children<'i, 'a>);

impl<'a> Entries<'_, 'a> {
    #[inline(always)]
    fn head(&mut self) -> Option<(u8, StrRef<'a>)> {
        let &[id, high, low, ref rest @ ..] = self.0.rest else {
            return None;
        };
        self.0.rest = rest;
        let key = self.0.rest.split_off(..text_length(high, low))?;
        Some((id, StrRef::new(key)))
    }
}

impl<'i, 'a> Iterator for Entries<'i, 'a> {
    type Item = Entry<'i, 'a>;

    #[inline(always)]
    fn next(&mut self) -> Option<Self::Item> {
        let (id, key) = self.head()?;
        let value = self.0.value(Kind::from_id(id)?)?;
        Some(Entry { key, value })
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        let left = self.clone().count();
        (left, Some(left))
    }
}

impl ExactSizeIterator for Entries<'_, '_> {}

pub(crate) struct MemberContents<'i, 'a>(Entries<'i, 'a>);

impl<'i, 'a> Iterator for MemberContents<'i, 'a> {
    type Item = (StrRef<'a>, Content<'i, 'a>);

    #[inline(always)]
    fn next(&mut self) -> Option<Self::Item> {
        let (id, key) = self.0.head()?;
        Some((key, self.0.0.content(Kind::from_id(id)?)?))
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.0.size_hint()
    }
}

impl ExactSizeIterator for MemberContents<'_, '_> {}

#[derive(Clone, Copy, Debug)]
pub struct ListView<'i, 'a>(TagView<'i, 'a>);

impl<'i, 'a> ListView<'i, 'a> {
    #[inline(always)]
    pub(crate) fn view(self) -> TagView<'i, 'a> {
        self.0
    }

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
    pub(crate) fn walk(self) -> Elements<'i, 'a> {
        let mut rest = self.0.payload;
        let (element, length) = list_head(&mut rest).unwrap_or_default();
        let (kind, left) = match Kind::from_id(element) {
            Some(kind) => (kind, usize::try_from(length).unwrap_or_default()),
            None => (Kind::Byte, 0),
        };
        Elements {
            left,
            kind,
            children: Children::of(self.0, rest),
        }
    }
}

pub(crate) struct Elements<'i, 'a> {
    kind: Kind,
    left: usize,
    children: Children<'i, 'a>,
}

impl<'i, 'a> Iterator for Elements<'i, 'a> {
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

impl ExactSizeIterator for Elements<'_, '_> {}

pub(crate) struct ElementContents<'i, 'a>(Elements<'i, 'a>);

impl<'i, 'a> Iterator for ElementContents<'i, 'a> {
    type Item = Content<'i, 'a>;

    #[inline(always)]
    fn next(&mut self) -> Option<Self::Item> {
        let elements = &mut self.0;
        if elements.kind == Kind::Compound {
            return elements.next().map(TagView::content);
        }
        elements.left = elements.left.checked_sub(1)?;
        elements.children.content(elements.kind)
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.0.size_hint()
    }
}

impl ExactSizeIterator for ElementContents<'_, '_> {}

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

#[inline(always)]
pub(crate) fn block_view(block: &Encoded, kind: Kind) -> TagView<'_, '_> {
    let (payload, slots, _) = block.parts();
    view_of(kind, payload, slots)
}

impl<'i, 'a> TagView<'i, 'a> {
    #[inline]
    pub(crate) fn elements(self) -> ElementContents<'i, 'a> {
        ElementContents(ListView(self).walk())
    }

    #[inline]
    pub(crate) fn members(self) -> MemberContents<'i, 'a> {
        MemberContents(CompoundView(self).walk())
    }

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
#[derive(Clone, Copy)]
pub(crate) struct Place {
    pub id: u8,
    pub start: usize,
    pub value: usize,
    pub end: usize,
    pub slot: usize,
    pub slots: usize,
}

#[inline(always)]
pub(crate) fn same_bytes(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let long = |b: &[u8; 16]| u128::from_ne_bytes(*b);
    let word = |b: &[u8; 8]| u64::from_ne_bytes(*b);
    let half = |b: &[u8; 4]| u32::from_ne_bytes(*b);
    if let (Some(c), Some(d), Some(e), Some(f)) = (
        a.first_chunk::<8>(),
        b.first_chunk::<8>(),
        a.last_chunk::<8>(),
        b.last_chunk::<8>(),
    ) {
        if let (Some(c), Some(d), Some(e), Some(f)) = (
            a.first_chunk::<16>(),
            b.first_chunk::<16>(),
            a.last_chunk::<16>(),
            b.last_chunk::<16>(),
        ) {
            if a.len() > 32 {
                return a == b;
            }
            return (long(c) ^ long(d)) | (long(e) ^ long(f)) == 0;
        }
        return (word(c) ^ word(d)) | (word(e) ^ word(f)) == 0;
    }
    if let (Some(c), Some(d), Some(e), Some(f)) = (
        a.first_chunk::<4>(),
        b.first_chunk::<4>(),
        a.last_chunk::<4>(),
        b.last_chunk::<4>(),
    ) {
        return (half(c) ^ half(d)) | (half(e) ^ half(f)) == 0;
    }
    a.first() == b.first() && a.last() == b.last() && a.get(1) == b.get(1)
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

const NO_ENTRY: usize = usize::MAX;
const NOWHERE: (usize, usize) = (NO_ENTRY, 0);

#[cold]
#[inline(never)]
fn near_end(
    payload: &[u8],
    slots: &[Slot],
    key: &[u8],
    mut start: usize,
    mut slot: usize,
) -> (usize, usize) {
    while let (Some(rest), Some(slots)) = (payload.get(start..), slots.get(slot..)) {
        let Some((name, size, own)) = step(rest, slots) else {
            break;
        };
        if same_bytes(name, key) {
            return (start, slot);
        }
        start += size;
        slot += own;
    }
    NOWHERE
}

#[inline(always)]
fn in_table(payload: &[u8], table: &[Slot], key: &[u8]) -> (usize, usize) {
    const ONES: u64 = 0x0001_0001_0001_0001;
    let Some((entries, tags)) = table.split_at_checked(table.len() - table.len().div_ceil(5))
    else {
        return NOWHERE;
    };
    let want = key_tag(key) * ONES;
    for (i, tags) in tags.iter().enumerate() {
        let x = u64::from_le_bytes(*tags) ^ want;
        let mut found = x.wrapping_sub(ONES) & !x & (ONES << 15);
        while found != 0 {
            let Some(entry) = entries.get(i * 4 + (found.trailing_zeros() / 16) as usize) else {
                return NOWHERE;
            };
            let start = slot_length(*entry);
            if payload
                .get(start + 3..start + 3 + key.len())
                .is_some_and(|k| same_bytes(k, key))
            {
                return (start, slot_inner(*entry));
            }
            found &= found - 1;
        }
    }
    NOWHERE
}

#[inline(always)]
pub(crate) fn locate(payload: &[u8], slots: &[Slot], table: &[Slot], key: &[u8]) -> (usize, usize) {
    let (place, _) = locate_with_id(payload, slots, table, key);
    place
}

#[inline(always)]
pub(crate) fn locate_with_id(
    payload: &[u8],
    slots: &[Slot],
    table: &[Slot],
    key: &[u8],
) -> ((usize, usize), u8) {
    let with_id = |at: (usize, usize)| (at, payload.get(at.0).copied().unwrap_or_default());
    if !table.is_empty() {
        return with_id(in_table(payload, table, key));
    }
    let (mut start, mut slot) = (0, 0);
    loop {
        let Some(head) = payload
            .get(start..start + 8)
            .and_then(|b| b.first_chunk::<8>())
        else {
            return if start + 1 == payload.len() {
                (NOWHERE, 0)
            } else {
                with_id(near_end(payload, slots, key, start, slot))
            };
        };
        let head = u64::from_le_bytes(*head);
        let length = if head & 0xFF00 == 0 {
            (head >> 16) as u8 as usize
        } else {
            long_length(head)
        };
        if length == key.len()
            && payload
                .get(start + 3..start + 3 + length)
                .is_some_and(|k| same_bytes(k, key))
        {
            return ((start, slot), head as u8);
        }
        let value = start + 3 + length;
        let Some((size, own)) = size_of_value(head as u8, payload, value, slots, slot) else {
            return (NOWHERE, 0);
        };
        start = value + size;
        slot += own;
    }
}
#[cold]
#[inline(never)]
fn long_length(head: u64) -> usize {
    ((head >> 8) as u16).swap_bytes().into()
}

#[inline(always)]
pub(crate) fn place_at(
    payload: &[u8],
    slots: &[Slot],
    (start, slot): (usize, usize),
    key: usize,
) -> Option<Place> {
    place_of_kind(*payload.get(start)?, payload, slots, (start, slot), key)
}

#[inline(always)]
pub(crate) fn place_of_kind(
    id: u8,
    payload: &[u8],
    slots: &[Slot],
    (start, slot): (usize, usize),
    key: usize,
) -> Option<Place> {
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
pub(crate) fn place_of(payload: &[u8], slots: &[Slot], key: &[u8]) -> Option<Place> {
    let (slots, table) = split(slots);
    place_at(
        payload,
        slots,
        locate(payload, slots, table, key),
        key.len(),
    )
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
    pub(crate) fn direct_child(
        self,
        slots: &'i [Slot],
        (start, slot): (usize, usize),
        key: usize,
        kind: Kind,
    ) -> Option<TagView<'i, 'a>> {
        let rest = self.payload.get(start + 3 + key..)?;
        if kind != Kind::Compound && *rest.first()? != COMPOUND_ID {
            return None;
        }
        let (own, after) = slots.get(slot..)?.split_first()?;
        Some(TagView {
            kind,
            payload: rest.get(..slot_length(*own))?,
            slots: after.get(..slot_inner(*own))?,
        })
    }
    #[inline(always)]
    pub(crate) fn flat_element(self, index: usize) -> Option<TagView<'i, 'a>> {
        let &[COMPOUND_ID, a, b, c, d] = self.payload.first_chunk::<5>()? else {
            return None;
        };
        let (bare, table) = table(self.slots)?;
        if bare.len() != u32::from_be_bytes([a, b, c, d]) as usize || bare.len() == table.len() {
            return None;
        }
        let from = index / FLAT;
        let before = bare
            .get(from * FLAT..index)?
            .iter()
            .fold(0, |n, s| n + slot_length(*s));
        let start = slot_length(*table.get(from)?) + before;
        let payload = self
            .payload
            .get(start..start + slot_length(*bare.get(index)?))?;
        Some(TagView {
            kind: Kind::Compound,
            payload,
            slots: &[],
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
        let (bare, table) = split(self.slots);
        let (start, slot, size, own);
        let flat = fixed(id);
        if flat != 0 {
            (start, slot, size, own) = (5 + index * flat, 0, flat, 0);
        } else if !table.is_empty() {
            if table.len() == count {
                let entry = *table.get(index)?;
                (start, slot) = (slot_length(entry), slot_inner(entry));
            } else {
                let from = index / FLAT;
                let before = bare
                    .get(from * FLAT..index)?
                    .iter()
                    .fold(0, |n, s| n + slot_length(*s));
                (start, slot) = (slot_length(*table.get(from)?) + before, index);
            }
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

#[cold]
#[inline(never)]
fn rare_place(payload: &[u8], slots: &[Slot], key: &str) -> (usize, usize) {
    if !is_rare(key.as_bytes()) {
        return NOWHERE;
    }
    let (slots, table) = split(slots);
    locate(payload, slots, table, &wire_key(key))
}

#[cold]
#[inline(never)]
fn rare_length(payload: &[u8], start: usize) -> usize {
    match payload.get(start + 1..start + 3) {
        Some([high, low]) => u16::from_be_bytes([*high, *low]).into(),
        _ => 0,
    }
}

#[inline(always)]
pub(crate) fn found<'t>(v: TagView<'t, 't>, key: &str) -> Option<TagView<'t, 't>> {
    let (_, payload, all) = v.parts();
    let (slots, table) = split(all);
    let mut at = locate(payload, slots, table, key.as_bytes());
    let mut length = key.len();
    if at.0 == NO_ENTRY {
        at = rare_place(payload, all, key);
        if at.0 == NO_ENTRY {
            return None;
        }
        length = rare_length(payload, at.0);
    }
    let place = place_at(payload, slots, at, length)?;
    v.at(slots, place, Kind::from_id(place.id)?)
}

#[inline(always)]
pub(crate) fn container<'t>(v: TagView<'t, 't>, key: &str, kind: Kind) -> Option<TagView<'t, 't>> {
    let (_, payload, all) = v.parts();
    let (slots, table) = split(all);
    let (at, id) = locate_with_id(payload, slots, table, key.as_bytes());
    if at.0 == NO_ENTRY {
        return rare_container(v, key, kind);
    }
    if id != kind.id() {
        return None;
    }
    let direct = v.direct_child(slots, at, key.len(), kind);
    if direct.is_some() || kind == Kind::Compound {
        return direct;
    }
    rare_container(v, key, kind)
}

#[cold]
#[inline(never)]
fn rare_container<'t>(v: TagView<'t, 't>, key: &str, kind: Kind) -> Option<TagView<'t, 't>> {
    found(v, key).filter(|v| v.encoded().kind() == kind)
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
