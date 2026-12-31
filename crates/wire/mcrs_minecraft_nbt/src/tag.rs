use alloc::borrow::Cow;
use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::{IntoIter, Vec};
use core::fmt;
use core::hash::{Hash, Hasher};
use core::{iter, mem};

use mcrs_minecraft_wire::{Decode, Encode, Sink};

use crate::big_endian::{BigEndian, IntArray, LongArray};
use crate::budget::Budget;
use crate::check::{Index, unite_repeated_keys};
use crate::encoded_tag::EncodedTag;
use crate::error::{MAX_DEPTH, MalformedString, ReadError, WriteError};
use crate::kind::{
    BYTE_ID, COMPOUND_ID, DOUBLE_ID, END_ID, INT_ID, Kind, LIST_ID, LONG_ID, STRING_ID,
};
use crate::number::{
    Number, double_identity, float_identity, positive_zero_f32, positive_zero_f64,
};
use crate::payload::{
    Encoded, Head, RARE, bare, copy_small, digest_bytes, has_table, mix, put_word, root_kind,
};
use crate::string::{
    NO_TEXT, SHORT_TEXT, TagString, Text, TextRef, is_rare, put_string, put_text, set_text,
    short_place,
};
use crate::view::{
    Child, CompoundView, Container, Content, Elements, ListView, Members, Place, TagView,
    canonical_lists, is_wrapper, place_of, unwrapped, view_of, wire_key,
};
use crate::wire::{Output, SinkOutput, array, check_length, check_level, count};

const MOVED: usize = 1 << 16;
const OPENED: usize = 512;
const NO_STRING_MOVE: usize = 2048;
const LARGEST_BLOCK: usize = i32::MAX as usize;

type Node = (TagString, Tag);

#[inline(always)]
fn seek(v: &[Node], key: &str) -> Option<usize> {
    let b = key.as_bytes();
    if b.len() > SHORT_TEXT {
        return v
            .iter()
            .position(|(k, _)| matches!(&k.0, Text::Long(k) if k.as_bytes() == b));
    }
    let same = short_place(b)?;
    v.iter().position(|(k, _)| same(k))
}

#[inline(always)]
fn lower(levels: u32) -> u32 {
    (levels & RARE) | (levels & !RARE).saturating_sub(1)
}

fn roomy(v: TagView<'_, '_>, levels: u32) -> Tag {
    let (kind, payload, slots) = v.parts();
    match kind {
        Kind::Compound => Tag::Compound(Compound(Body::Encoded(Encoded::new(
            payload, slots, levels, 64,
        )))),
        _ => build(v, levels),
    }
}

struct Stored {
    old: Option<Tag>,
}

fn tag_at(block: &Encoded, place: Place) -> Option<Tag> {
    let (payload, slots, levels) = block.parts();
    let value = view_of(Kind::Compound, payload, slots).at(
        bare(slots, Kind::Compound),
        place,
        Kind::from_id(place.id)?,
    )?;
    Some(build(value, lower(levels)))
}

#[inline]
fn set(encoded: &mut Encoded, key: &str, value: &Tag) -> Option<Stored> {
    let (payload, slots, _) = encoded.parts();
    let place = place_of(encoded, key.as_bytes());
    let number = match value {
        Tag::Byte(v) => (*v as u64, 1),
        Tag::Short(v) => (*v as u64, 2),
        Tag::Int(v) => (*v as u64, 4),
        Tag::Long(v) => (*v as u64, 8),
        Tag::Float(v) => (positive_zero_f32(*v).to_bits().into(), 4),
        Tag::Double(v) => (positive_zero_f64(*v).to_bits(), 8),
        _ => (0, 0),
    };
    if let Some(p) = place
        && p.end - p.value == number.1
        && p.slots == 0
    {
        let start = encoded.head().start as usize + p.start;
        let value_start = start + p.value - p.start;
        let old_kind = Kind::from_id(p.id)?;
        let old = build(view_of(old_kind, payload.get(p.value..p.end)?, &[]), 0);
        *encoded.0.get_mut(start)? = value.kind().id();
        let bytes = number.0.to_be_bytes();
        copy_small(&mut encoded.0, value_start, bytes.get(8 - number.1..)?);
        return Some(Stored { old: Some(old) });
    }
    if place.is_none()
        && number.1 != 0
        && !is_rare(key.as_bytes())
        && !has_table(slots)
        && encoded.append(value.kind(), key.as_bytes(), number)
    {
        return Some(Stored { old: None });
    }
    let (payload, _, _) = encoded.parts();
    let h = encoded.head();
    let end = (h.start + h.length) as usize;
    if encoded.0.len() > LARGEST_BLOCK
        || (payload.len() <= OPENED && (end + 32 > encoded.0.len() || h.is_taken()))
    {
        return None;
    }
    if key.len() > SHORT_TEXT || is_rare(key.as_bytes()) {
        return None;
    }
    let mut entry = [0; 64];
    copy_small(&mut entry, 3, key.as_bytes());
    [entry[0], entry[2]] = [value.kind().id(), key.len() as u8];
    let mut at = 3 + key.len();
    match value {
        _ if number.1 != 0 => {
            put_word(&mut entry, at, number);
            at += number.1;
        }
        Tag::String(TagString(Text::Short(n, a))) if n.plain() => {
            put_word(&mut entry, at, (n.len() as u64, 2));
            if let Some(to) = entry
                .get_mut(at + 2..)
                .and_then(|e| e.first_chunk_mut::<SHORT_TEXT>())
            {
                *to = *a;
            }
            at += 2 + n.len();
        }
        _ => return None,
    }
    let entry = entry.get(..at)?;
    let Some(p) = place else {
        let end = payload.len() - 1;
        encoded.splice(end, end, 0..0, entry);
        return Some(Stored { old: None });
    };
    if payload.len() - p.end > MOVED && p.end - p.start != entry.len() {
        return None;
    }
    let old = tag_at(encoded, p)?;
    encoded.splice(p.start, p.end, p.slot..p.slot + p.slots, entry);
    Some(Stored { old: Some(old) })
}

#[derive(Clone)]
pub enum Tag {
    Byte(i8),
    Short(i16),
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
    ByteArray(Box<[u8]>),
    String(TagString),
    List(List),
    Compound(Compound),
    IntArray(IntArray),
    LongArray(LongArray),
}

#[derive(Clone)]
pub struct List(Items);

#[derive(Clone)]
enum Items {
    Encoded(Encoded),
    Owned(Vec<Tag>),
    Patched(Box<Patched>),
}

#[derive(Clone)]
struct Patched {
    base: Encoded,
    edits: Vec<Edit>,
}

#[derive(Clone)]
struct Edit {
    index: u32,
    start: u32,
    end: u32,
    tag: Tag,
}

#[derive(Clone)]
pub struct Compound(Body);

#[derive(Clone)]
enum Body {
    Encoded(Encoded),
    Owned(Vec<Node>),
}

#[derive(Clone, Copy, Debug)]
pub enum TagRef<'t> {
    Byte(i8),
    Short(i16),
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
    ByteArray(&'t [u8]),
    String(TextRef<'t>),
    List(ListRef<'t>),
    Compound(CompoundRef<'t>),
    IntArray(BigEndian<'t, 4>),
    LongArray(BigEndian<'t, 8>),
}

#[derive(Clone, Copy)]
pub struct ListRef<'t>(ListForm<'t>);

#[derive(Clone, Copy)]
enum ListForm<'t> {
    Encoded(Container<'t>),
    Owned(&'t [Tag]),
    Patched(&'t Patched),
}

#[derive(Clone, Copy)]
pub struct CompoundRef<'t>(CompoundForm<'t>);

#[derive(Clone, Copy)]
enum CompoundForm<'t> {
    Encoded(Container<'t>),
    Owned(&'t [Node]),
}

#[inline(always)]
fn decode<'t, const WALK: bool>(container: Container<'t>, child: &mut Child) -> Option<TagRef<'t>> {
    let inside = container.inside(*child);
    Some(match Kind::from_id(child.id)? {
        Kind::Byte => TagRef::Byte(i8::from_be_bytes(container.take(child)?)),
        Kind::Short => TagRef::Short(i16::from_be_bytes(container.take(child)?)),
        Kind::Int => TagRef::Int(i32::from_be_bytes(container.take(child)?)),
        Kind::Long => TagRef::Long(i64::from_be_bytes(container.take(child)?)),
        Kind::Float => TagRef::Float(positive_zero_f32(f32::from_be_bytes(
            container.take(child)?,
        ))),
        Kind::Double => TagRef::Double(positive_zero_f64(f64::from_be_bytes(
            container.take(child)?,
        ))),
        Kind::String => TagRef::String(TextRef::wire(container.take_text(child)?)),
        Kind::ByteArray => TagRef::ByteArray(container.take_array(child, 1)?),
        Kind::IntArray => TagRef::IntArray(BigEndian::new(container.take_array(child, 4)?)),
        Kind::LongArray => TagRef::LongArray(BigEndian::new(container.take_array(child, 8)?)),
        Kind::List => {
            if WALK {
                *child = container.after_list(*child)?;
            }
            encoded_list(inside)
        }
        Kind::Compound => {
            if WALK {
                *child = container.after_container(*child)?;
            }
            encoded_compound(inside)
        }
    })
}

#[inline(never)]
fn decode_element(container: Container<'_>, index: usize) -> Option<TagRef<'_>> {
    decode::<false>(container, &mut container.element(index)?)
}

#[cold]
#[inline(never)]
fn decode_wrapped(container: Container<'_>, child: Child) -> Option<TagRef<'_>> {
    decode::<false>(container, &mut container.wrapped(child))
}

#[inline(always)]
fn encoded_list(container: Container<'_>) -> TagRef<'_> {
    TagRef::List(ListRef(ListForm::Encoded(container)))
}

#[inline(always)]
fn encoded_compound(container: Container<'_>) -> TagRef<'_> {
    TagRef::Compound(CompoundRef(CompoundForm::Encoded(container)))
}

struct EncodedEntries<'t>(Members<'t>);

impl<'t> Iterator for EncodedEntries<'t> {
    type Item = (TextRef<'t>, TagRef<'t>);

    #[inline(always)]
    fn next(&mut self) -> Option<Self::Item> {
        let (key, mut child) = self.0.head()?;
        let value = decode::<true>(self.0.container, &mut child)?;
        self.0.next = child;
        Some((TextRef::wire(key), value))
    }

    #[inline(always)]
    fn fold<A, F: FnMut(A, Self::Item) -> A>(mut self, start: A, mut add: F) -> A {
        let mut sum = start;
        let container = self.0.container;
        while let Some((key, mut child)) = self.0.head() {
            let key = TextRef::wire(key);
            if child.id == COMPOUND_ID {
                let Some(next) = container.after_container(child) else {
                    break;
                };
                self.0.next = next;
                sum = add(sum, (key, encoded_compound(container.inside(child))));
                continue;
            }
            if child.id == LIST_ID {
                let Some(next) = container.after_list(child) else {
                    break;
                };
                self.0.next = next;
                sum = add(sum, (key, encoded_list(container.inside(child))));
                continue;
            }
            let Some(value) = decode::<true>(container, &mut child) else {
                break;
            };
            self.0.next = child;
            sum = add(sum, (key, value));
        }
        sum
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        let left = self.0.clone().count();
        (left, Some(left))
    }
}

impl ExactSizeIterator for EncodedEntries<'_> {}

struct EncodedItems<'t>(Elements<'t>);

impl<'t> EncodedItems<'t> {
    #[inline(always)]
    fn compound(&mut self) -> Option<TagRef<'t>> {
        let Elements {
            container, next, ..
        } = &mut self.0;
        let child = *next;
        *next = container.after_container(child)?;
        if container.is_wrapper(child) {
            return decode_wrapped(*container, child);
        }
        Some(encoded_compound(container.inside(child)))
    }
}

impl<'t> Iterator for EncodedItems<'t> {
    type Item = TagRef<'t>;

    #[inline(always)]
    fn next(&mut self) -> Option<Self::Item> {
        self.0.left = self.0.left.checked_sub(1)?;
        if self.0.next.id == COMPOUND_ID {
            return self.compound();
        }
        decode::<true>(self.0.container, &mut self.0.next)
    }

    #[inline(always)]
    fn fold<A, F: FnMut(A, Self::Item) -> A>(mut self, start: A, mut add: F) -> A {
        let mut sum = start;
        if self.0.next.id == COMPOUND_ID {
            for _ in 0..self.0.left {
                let Some(compound) = self.compound() else {
                    break;
                };
                sum = add(sum, compound);
            }
            return sum;
        }
        for tag in self {
            sum = add(sum, tag);
        }
        sum
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.0.left, Some(self.0.left))
    }
}

impl ExactSizeIterator for EncodedItems<'_> {}

#[inline(always)]
fn build(v: TagView<'_, '_>, levels: u32) -> Tag {
    let (_, payload, slots) = v.parts();
    match v.content() {
        Content::List(_) => Tag::List(List(Items::Encoded(Encoded::new(
            payload, slots, levels, 0,
        )))),
        Content::Compound(_) => Tag::Compound(Compound(Body::Encoded(Encoded::new(
            payload, slots, levels, 0,
        )))),
        leaf => leaf_tag(leaf),
    }
}

#[inline(always)]
fn leaf_tag(leaf: Content<'_, '_>) -> Tag {
    match leaf {
        Content::Byte(x) => Tag::Byte(x),
        Content::Short(x) => Tag::Short(x),
        Content::Int(x) => Tag::Int(x),
        Content::Long(x) => Tag::Long(x),
        Content::Float(x) => Tag::Float(x),
        Content::Double(x) => Tag::Double(x),
        Content::String(x) => Tag::String(TagString::wire(x.as_bytes())),
        Content::ByteArray(x) => Tag::ByteArray(x.into()),
        Content::IntArray(x) => Tag::IntArray(x.into()),
        Content::LongArray(x) => Tag::LongArray(x.into()),
        Content::List(_) => Tag::List(List::default()),
        Content::Compound(_) => Tag::Compound(Compound::new()),
    }
}

#[inline(never)]
fn full_leaf(v: TagView<'_, '_>) -> Tag {
    leaf_tag(v.content())
}

fn full(v: TagView<'_, '_>) -> Tag {
    if let Some(l) = v.as_list() {
        full_list(l)
    } else if let Some(c) = v.as_compound() {
        full_compound(c)
    } else {
        full_leaf(v)
    }
}

#[inline(never)]
fn full_list(l: ListView<'_, '_>) -> Tag {
    let mut out = Vec::with_capacity(l.len());
    for v in l.iter() {
        out.push(full(v));
    }
    Tag::List(List(Items::Owned(out)))
}

#[inline(never)]
fn full_compound(c: CompoundView<'_, '_>) -> Tag {
    let mut out = Vec::with_capacity(c.entries().count());
    for e in c.entries() {
        out.push((TagString::wire(e.key().as_bytes()), full(e.value())));
    }
    Tag::Compound(Compound(Body::Owned(unite_repeated_keys(out))))
}

impl Tag {
    pub fn read(
        input: &mut &[u8],
        budget: &mut Budget,
        index: &mut Index,
    ) -> Result<Self, ReadError> {
        let mut rest = *input;
        let kind = root_kind(&mut rest)?;
        let tag = Self::read_payload(&mut rest, kind, budget, index)?;
        *input = rest;
        Ok(tag)
    }

    #[inline]
    fn read_payload(
        input: &mut &[u8],
        kind: Kind,
        budget: &mut Budget,
        index: &mut Index,
    ) -> Result<Self, ReadError> {
        let (rest, facts) = index.tree_pass(input, kind, budget)?;
        let payload = input.get(..input.len() - rest.len()).unwrap_or_default();
        *input = rest;
        let slots = index.slots().get(1..).unwrap_or_default();
        if slots.len() > LARGEST_BLOCK {
            return Err(ReadError::TooLarge);
        }
        let v = view_of(kind, payload, slots);
        if facts.odd
            || Encoded::size(payload.len(), slots.len()) > LARGEST_BLOCK
            || (facts.wrappers && !canonical_lists(v))
        {
            return Ok(full(v));
        }
        let mut tag = if index.is_spared(payload) && kind == Kind::Compound {
            Self::Compound(Compound(Body::Encoded(index.spared(payload, facts.levels))))
        } else {
            build(v, facts.levels)
        };
        if !index.fixes().is_empty()
            && let Self::List(List(Items::Encoded(e))) | Self::Compound(Compound(Body::Encoded(e))) =
                &mut tag
        {
            let start = e.head().start;
            for at in index.fixes() {
                if let Some(b) = e.0.get_mut((start + at) as usize) {
                    *b = 0;
                }
            }
        }
        Ok(tag)
    }

    pub fn from_encoded(encoded: EncodedTag<'_>) -> Result<Self, MalformedString> {
        Self::read_payload(
            &mut encoded.payload(),
            encoded.kind(),
            &mut Budget::unlimited(),
            &mut Index::default(),
        )
        .map_err(|_| MalformedString)
    }

    #[must_use]
    pub fn float(value: f32) -> Self {
        Self::Float(positive_zero_f32(value))
    }

    #[must_use]
    pub fn double(value: f64) -> Self {
        Self::Double(positive_zero_f64(value))
    }

    #[inline(always)]
    #[must_use]
    pub fn kind(&self) -> Kind {
        match self {
            Self::Byte(_) => Kind::Byte,
            Self::Short(_) => Kind::Short,
            Self::Int(_) => Kind::Int,
            Self::Long(_) => Kind::Long,
            Self::Float(_) => Kind::Float,
            Self::Double(_) => Kind::Double,
            Self::ByteArray(_) => Kind::ByteArray,
            Self::String(_) => Kind::String,
            Self::List(_) => Kind::List,
            Self::Compound(_) => Kind::Compound,
            Self::IntArray(_) => Kind::IntArray,
            Self::LongArray(_) => Kind::LongArray,
        }
    }

    #[inline]
    #[must_use]
    pub fn view(&self) -> TagRef<'_> {
        match self {
            Self::Byte(x) => TagRef::Byte(*x),
            Self::Short(x) => TagRef::Short(*x),
            Self::Int(x) => TagRef::Int(*x),
            Self::Long(x) => TagRef::Long(*x),
            Self::Float(x) => TagRef::Float(positive_zero_f32(*x)),
            Self::Double(x) => TagRef::Double(positive_zero_f64(*x)),
            Self::ByteArray(x) => TagRef::ByteArray(x),
            Self::String(x) => TagRef::String(x.into()),
            Self::List(x) => TagRef::List(x.view()),
            Self::Compound(x) => TagRef::Compound(x.view()),
            Self::IntArray(x) => TagRef::IntArray(x.view()),
            Self::LongArray(x) => TagRef::LongArray(x.view()),
        }
    }

    #[must_use]
    pub fn heap_bytes(&self) -> usize {
        match self {
            Self::ByteArray(x) => x.len(),
            Self::String(x) => x.heap_bytes(),
            Self::List(x) => x.heap_bytes(),
            Self::Compound(x) => x.heap_bytes(),
            Self::IntArray(x) => size_of_val(x.view().as_chunks()),
            Self::LongArray(x) => size_of_val(x.view().as_chunks()),
            Self::Byte(_)
            | Self::Short(_)
            | Self::Int(_)
            | Self::Long(_)
            | Self::Float(_)
            | Self::Double(_) => 0,
        }
    }

    pub fn matches(&self, actual: TagRef<'_>) -> bool {
        matches(self.view(), actual)
    }

    pub fn write(&self, out: &mut Vec<u8>) -> Result<(), WriteError> {
        let start = out.len();
        out.push(self.kind().id());
        let result = put(out, self, 0);
        check_length(out, start, result)
    }

    #[inline]
    #[must_use]
    pub fn as_number(&self) -> Option<Number> {
        Some(match *self {
            Self::Byte(value) => Number::Byte(value),
            Self::Short(value) => Number::Short(value),
            Self::Int(value) => Number::Int(value),
            Self::Long(value) => Number::Long(value),
            Self::Float(value) => Number::Float(value),
            Self::Double(value) => Number::Double(value),
            _ => return None,
        })
    }

    #[inline]
    #[must_use]
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::String(value) => Some(value),
            _ => None,
        }
    }

    #[inline]
    #[must_use]
    pub fn as_list(&self) -> Option<&List> {
        match self {
            Self::List(value) => Some(value),
            _ => None,
        }
    }

    #[inline]
    pub fn as_list_mut(&mut self) -> Option<&mut List> {
        match self {
            Self::List(value) => Some(value),
            _ => None,
        }
    }

    #[inline]
    #[must_use]
    pub fn as_compound(&self) -> Option<&Compound> {
        match self {
            Self::Compound(value) => Some(value),
            _ => None,
        }
    }

    #[inline]
    pub fn as_compound_mut(&mut self) -> Option<&mut Compound> {
        match self {
            Self::Compound(value) => Some(value),
            _ => None,
        }
    }

    #[must_use]
    pub fn levels(&self) -> u32 {
        levels(self.view())
    }
}

fn levels(tag: TagRef<'_>) -> u32 {
    let mut deepest = 0;
    let mut pending = Vec::new();
    let mut next = Some((tag, 0));
    while let Some((tag, around)) = next {
        let below = match tag {
            TagRef::List(ListRef(ListForm::Encoded(c))) => c.view(Kind::List).encoded().levels(),
            TagRef::Compound(CompoundRef(CompoundForm::Encoded(c))) => {
                c.view(Kind::Compound).encoded().levels()
            }
            TagRef::List(list) => {
                let mixed = list.is_mixed();
                let mut below = 1;
                for element in list.iter() {
                    let wrapped = u32::from(is_wrapped(mixed, element));
                    below = below.max(1 + wrapped);
                    if element.is_container() {
                        pending.push((element, around + 1 + wrapped));
                    }
                }
                below
            }
            TagRef::Compound(compound) => {
                let values = compound.iter().map(|(_, tag)| (tag, around + 1));
                pending.extend(values.filter(|(tag, _)| tag.is_container()));
                1
            }
            _ => 0,
        };
        deepest = deepest.max(around + below);
        if deepest > MAX_DEPTH {
            return MAX_DEPTH + 1;
        }
        next = pending.pop();
    }
    deepest
}

fn is_wrapped(mixed: bool, element: TagRef<'_>) -> bool {
    match element {
        TagRef::Compound(compound) => compound.is_wrapper(),
        _ => mixed,
    }
}

fn matches(expected: TagRef<'_>, actual: TagRef<'_>) -> bool {
    match (expected, actual) {
        (TagRef::Compound(expected), TagRef::Compound(actual)) => {
            expected.iter().all(|(key, expected)| {
                actual
                    .get(&key.as_str())
                    .is_some_and(|actual| matches(expected, actual))
            })
        }
        (TagRef::List(expected), TagRef::List(actual)) if expected.is_empty() => actual.is_empty(),
        (TagRef::List(expected), TagRef::List(actual)) => {
            actual.len() >= expected.len()
                && expected
                    .iter()
                    .all(|expected| actual.iter().any(|actual| matches(expected, actual)))
        }
        _ => same(expected, actual),
    }
}

impl<'t> TagRef<'t> {
    #[inline]
    #[must_use]
    pub fn kind(self) -> Kind {
        match self {
            Self::Byte(_) => Kind::Byte,
            Self::Short(_) => Kind::Short,
            Self::Int(_) => Kind::Int,
            Self::Long(_) => Kind::Long,
            Self::Float(_) => Kind::Float,
            Self::Double(_) => Kind::Double,
            Self::ByteArray(_) => Kind::ByteArray,
            Self::String(_) => Kind::String,
            Self::List(_) => Kind::List,
            Self::Compound(_) => Kind::Compound,
            Self::IntArray(_) => Kind::IntArray,
            Self::LongArray(_) => Kind::LongArray,
        }
    }

    #[inline]
    fn is_container(self) -> bool {
        matches!(self, Self::List(_) | Self::Compound(_))
    }

    #[inline]
    #[must_use]
    pub fn as_number(self) -> Option<Number> {
        Some(match self {
            Self::Byte(value) => Number::Byte(value),
            Self::Short(value) => Number::Short(value),
            Self::Int(value) => Number::Int(value),
            Self::Long(value) => Number::Long(value),
            Self::Float(value) => Number::Float(value),
            Self::Double(value) => Number::Double(value),
            _ => return None,
        })
    }

    #[inline]
    #[must_use]
    pub fn as_str(self) -> Option<TextRef<'t>> {
        match self {
            Self::String(value) => Some(value),
            _ => None,
        }
    }

    #[inline]
    #[must_use]
    pub fn as_list(self) -> Option<ListRef<'t>> {
        match self {
            Self::List(value) => Some(value),
            _ => None,
        }
    }

    #[inline]
    #[must_use]
    pub fn as_compound(self) -> Option<CompoundRef<'t>> {
        match self {
            Self::Compound(value) => Some(value),
            _ => None,
        }
    }

    #[must_use]
    pub fn to_tag(self) -> Tag {
        match self {
            Self::Byte(value) => Tag::Byte(value),
            Self::Short(value) => Tag::Short(value),
            Self::Int(value) => Tag::Int(value),
            Self::Long(value) => Tag::Long(value),
            Self::Float(value) => Tag::Float(value),
            Self::Double(value) => Tag::Double(value),
            Self::ByteArray(value) => Tag::ByteArray(value.into()),
            Self::String(value) => Tag::String(value.into()),
            Self::List(value) => Tag::List(value.to_list()),
            Self::Compound(value) => Tag::Compound(value.to_compound()),
            Self::IntArray(value) => Tag::IntArray(value.into()),
            Self::LongArray(value) => Tag::LongArray(value.into()),
        }
    }

    pub fn write(self, out: &mut Vec<u8>) -> Result<(), WriteError> {
        let start = out.len();
        out.push(self.kind().id());
        let result = put_ref(out, self);
        check_length(out, start, result)
    }
}

impl<'t> From<&'t Tag> for TagRef<'t> {
    #[inline]
    fn from(tag: &'t Tag) -> Self {
        tag.view()
    }
}

impl Default for List {
    fn default() -> Self {
        Self(Items::Owned(Vec::new()))
    }
}

impl List {
    #[inline(always)]
    #[must_use]
    pub fn view(&self) -> ListRef<'_> {
        ListRef(match &self.0 {
            Items::Encoded(e) => ListForm::Encoded(Container::of(e)),
            Items::Owned(v) => ListForm::Owned(v),
            Items::Patched(p) => ListForm::Patched(p),
        })
    }

    #[inline]
    #[must_use]
    pub fn len(&self) -> usize {
        self.view().len()
    }

    #[inline]
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.view().is_empty()
    }

    #[inline(always)]
    #[must_use]
    pub fn get(&self, index: usize) -> Option<TagRef<'_>> {
        self.view().get(index)
    }

    #[inline(always)]
    #[must_use]
    pub fn get_compound(&self, index: usize) -> Option<CompoundRef<'_>> {
        self.view().get_compound(index)
    }

    #[inline]
    pub fn iter(&self) -> impl ExactSizeIterator<Item = TagRef<'_>> {
        self.view().iter()
    }

    pub fn get_mut(&mut self, index: usize) -> Option<&mut Tag> {
        if let Items::Encoded(e) = &mut self.0 {
            let base = mem::take(e);
            self.0 = Items::Patched(Box::new(Patched {
                base,
                edits: Vec::new(),
            }));
        }
        let patched = match &mut self.0 {
            Items::Owned(v) => return v.get_mut(index),
            Items::Patched(p) => p,
            Items::Encoded(_) => return None,
        };
        let at = match patched.edit(index) {
            Ok(at) => at,
            Err(at) => {
                let (place, element) = Container::of(&patched.base)
                    .view(Kind::List)
                    .element(index)?;
                let edit = Edit {
                    index: index as u32,
                    start: place.start as u32,
                    end: place.end as u32,
                    tag: roomy(unwrapped(element), lower(patched.base.head().levels)),
                };
                patched.edits.insert(at, edit);
                at
            }
        };
        patched.edits.get_mut(at).map(|e| &mut e.tag)
    }

    pub fn items_mut(&mut self) -> &mut Vec<Tag> {
        loop {
            let (base, edits) = match self.0 {
                Items::Owned(ref mut v) => return v,
                Items::Encoded(ref mut e) => (mem::take(e), Vec::new()),
                Items::Patched(ref mut p) => (mem::take(&mut p.base), mem::take(&mut p.edits)),
            };
            self.0 = Items::Owned(open_list(&base, edits));
        }
    }

    #[must_use]
    pub fn into_items(mut self) -> Vec<Tag> {
        mem::take(self.items_mut())
    }

    fn heap_bytes(&self) -> usize {
        match &self.0 {
            Items::Encoded(e) => e.0.len(),
            Items::Owned(v) => {
                v.capacity() * size_of::<Tag>() + v.iter().map(Tag::heap_bytes).sum::<usize>()
            }
            Items::Patched(p) => {
                size_of::<Patched>()
                    + p.base.0.len()
                    + p.edits.capacity() * size_of::<Edit>()
                    + p.edits.iter().map(|e| e.tag.heap_bytes()).sum::<usize>()
            }
        }
    }
}

fn open_list(base: &Encoded, edits: Vec<Edit>) -> Vec<Tag> {
    let levels = lower(base.head().levels);
    let mut out: Vec<Tag> = Container::of(base)
        .view(Kind::List)
        .as_list()
        .map(|l| l.iter().map(|v| build(v, levels)).collect())
        .unwrap_or_default();
    for e in edits {
        if let Some(t) = out.get_mut(e.index as usize) {
            *t = e.tag;
        }
    }
    out
}

impl Patched {
    fn edit(&self, index: usize) -> Result<usize, usize> {
        self.edits
            .binary_search_by(|e| (e.index as usize).cmp(&index))
    }

    #[inline(never)]
    fn element(&self, index: usize) -> Option<TagRef<'_>> {
        if let Ok(at) = self.edit(index) {
            return self.edits.get(at).map(|e| e.tag.view());
        }
        decode_element(Container::of(&self.base), index)
    }
}

impl From<Vec<Tag>> for List {
    #[inline]
    fn from(items: Vec<Tag>) -> Self {
        Self(Items::Owned(items))
    }
}

impl FromIterator<Tag> for List {
    fn from_iter<T: IntoIterator<Item = Tag>>(items: T) -> Self {
        Vec::from_iter(items).into()
    }
}

impl IntoIterator for List {
    type Item = Tag;
    type IntoIter = IntoIter<Tag>;

    fn into_iter(self) -> Self::IntoIter {
        self.into_items().into_iter()
    }
}

impl<'t> ListRef<'t> {
    #[inline]
    #[must_use]
    pub fn len(self) -> usize {
        match self.0 {
            ListForm::Encoded(c) => c.list_length(),
            ListForm::Owned(v) => v.len(),
            ListForm::Patched(p) => Container::of(&p.base).list_length(),
        }
    }

    #[inline]
    #[must_use]
    pub fn is_empty(self) -> bool {
        self.len() == 0
    }

    #[inline(always)]
    #[must_use]
    pub fn get(self, index: usize) -> Option<TagRef<'t>> {
        match self.0 {
            ListForm::Encoded(c) => match c.plain_element(index) {
                Some(c) => Some(TagRef::Compound(CompoundRef(CompoundForm::Encoded(c)))),
                None => decode_element(c, index),
            },
            ListForm::Owned(v) => v.get(index).map(Tag::view),
            ListForm::Patched(p) => p.element(index),
        }
    }

    #[inline(always)]
    #[must_use]
    pub fn get_compound(self, index: usize) -> Option<CompoundRef<'t>> {
        self.get(index)?.as_compound()
    }

    #[inline]
    pub fn iter(self) -> impl ExactSizeIterator<Item = TagRef<'t>> {
        match self.0 {
            ListForm::Encoded(c) => Either::Left(EncodedItems(c.elements())),
            ListForm::Owned(v) => Either::Right(Either::Left(v.iter().map(Tag::view))),
            ListForm::Patched(p) => {
                let mut edits = p.edits.iter().peekable();
                let base = EncodedItems(Container::of(&p.base).elements()).enumerate();
                Either::Right(Either::Right(base.map(move |(index, element)| {
                    match edits.next_if(|e| e.index as usize == index) {
                        Some(edit) => edit.tag.view(),
                        None => element,
                    }
                })))
            }
        }
    }

    fn is_mixed(self) -> bool {
        let mut kinds = self.iter().map(TagRef::kind);
        let first = kinds.next();
        kinds.any(|kind| Some(kind) != first)
    }

    #[must_use]
    pub fn to_list(self) -> List {
        List(match self.0 {
            ListForm::Encoded(c) => Items::Encoded(copy_of(c.view(Kind::List))),
            ListForm::Owned(v) => Items::Owned(v.to_vec()),
            ListForm::Patched(p) => Items::Patched(Box::new(p.clone())),
        })
    }
}

fn copy_of(v: TagView<'_, '_>) -> Encoded {
    let (_, payload, slots) = v.parts();
    Encoded::new(payload, slots, v.encoded().tree_levels(), 0)
}

enum Either<L, R> {
    Left(L),
    Right(R),
}

impl<L: Iterator, R: Iterator<Item = L::Item>> Iterator for Either<L, R> {
    type Item = L::Item;

    #[inline(always)]
    fn next(&mut self) -> Option<Self::Item> {
        match self {
            Self::Left(left) => left.next(),
            Self::Right(right) => right.next(),
        }
    }

    #[inline(always)]
    fn fold<A, F: FnMut(A, Self::Item) -> A>(self, start: A, add: F) -> A {
        match self {
            Self::Left(left) => left.fold(start, add),
            Self::Right(right) => right.fold(start, add),
        }
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        match self {
            Self::Left(left) => left.size_hint(),
            Self::Right(right) => right.size_hint(),
        }
    }
}

impl<L: ExactSizeIterator, R: ExactSizeIterator<Item = L::Item>> ExactSizeIterator
    for Either<L, R>
{
}

impl Default for Compound {
    fn default() -> Self {
        Self::new()
    }
}

impl Compound {
    #[must_use]
    pub const fn new() -> Self {
        Self(Body::Owned(Vec::new()))
    }

    #[inline(always)]
    #[must_use]
    pub fn view(&self) -> CompoundRef<'_> {
        CompoundRef(match &self.0 {
            Body::Encoded(e) => CompoundForm::Encoded(Container::of(e)),
            Body::Owned(v) => CompoundForm::Owned(v),
        })
    }

    #[inline]
    #[must_use]
    pub fn len(&self) -> usize {
        self.view().len()
    }

    #[inline]
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.view().is_empty()
    }

    #[inline]
    #[must_use]
    pub fn contains_key(&self, key: &str) -> bool {
        self.view().contains_key(key)
    }

    #[inline(always)]
    #[must_use]
    pub fn get(&self, key: &str) -> Option<TagRef<'_>> {
        self.view().get(key)
    }

    #[inline(always)]
    #[must_use]
    pub fn get_list(&self, key: &str) -> Option<ListRef<'_>> {
        self.view().get_list(key)
    }

    #[inline(always)]
    #[must_use]
    pub fn get_compound(&self, key: &str) -> Option<CompoundRef<'_>> {
        self.view().get_compound(key)
    }

    #[inline]
    #[must_use]
    pub fn get_str(&self, key: &str) -> Option<Cow<'_, str>> {
        self.view().get_str(key)
    }

    #[inline]
    pub fn iter(&self) -> impl ExactSizeIterator<Item = (TextRef<'_>, TagRef<'_>)> {
        self.view().iter()
    }

    #[must_use]
    pub fn levels(&self) -> u32 {
        self.view().levels()
    }

    pub fn matches(&self, actual: CompoundRef<'_>) -> bool {
        matches(TagRef::Compound(self.view()), TagRef::Compound(actual))
    }

    #[must_use]
    pub fn heap_bytes(&self) -> usize {
        match &self.0 {
            Body::Encoded(e) => e.0.len(),
            Body::Owned(v) => {
                v.capacity() * size_of::<Node>()
                    + v.iter()
                        .map(|(k, v)| k.heap_bytes() + v.heap_bytes())
                        .sum::<usize>()
            }
        }
    }

    pub fn write_network(&self, out: &mut Vec<u8>) -> Result<(), WriteError> {
        let start = out.len();
        out.push(COMPOUND_ID);
        let result = put_body(out, self, 0);
        check_length(out, start, result)
    }

    pub fn write_file(&self, out: &mut Vec<u8>, name: &str) -> Result<(), WriteError> {
        let start = out.len();
        out.push(COMPOUND_ID);
        let result = put_string(out, name).and_then(|()| put_body(out, self, 0));
        check_length(out, start, result)
    }

    #[inline]
    fn entries_mut(&mut self) -> &mut Vec<Node> {
        self.nodes(4)
    }

    #[inline]
    fn nodes(&mut self, room: usize) -> &mut Vec<Node> {
        loop {
            let e = match self.0 {
                Body::Owned(ref mut v) => return v,
                Body::Encoded(ref mut e) => mem::take(e),
            };
            self.0 = Body::Owned(open(e, room));
        }
    }

    #[inline]
    pub fn iter_mut(&mut self) -> impl ExactSizeIterator<Item = (&str, &mut Tag)> {
        self.entries_mut().iter_mut().map(|(k, v)| (k.as_str(), v))
    }

    pub fn retain(&mut self, mut keep: impl FnMut(&str, &mut Tag) -> bool) {
        self.entries_mut().retain_mut(|(k, v)| keep(k, v));
    }

    pub fn get_mut(&mut self, key: &str) -> Option<&mut Tag> {
        let v = self.entries_mut();
        let at = seek(v, key)?;
        v.get_mut(at).map(|(_, v)| v)
    }

    #[inline]
    pub fn insert(
        &mut self,
        key: impl AsRef<str> + Into<TagString>,
        value: impl Into<Tag>,
    ) -> Option<Tag> {
        let value = value.into();
        if let Body::Encoded(_) = self.0 {
            return self.insert_encoded(key.as_ref(), value);
        }
        self.insert_node(key, value)
    }

    #[inline(never)]
    fn insert_encoded(&mut self, key: &str, value: Tag) -> Option<Tag> {
        if let Body::Encoded(e) = &mut self.0 {
            let h = e.head();
            let small_taken = h.is_taken() && h.length as usize <= OPENED;
            if !small_taken && let Some(stored) = set(e, key, &value) {
                return stored.old;
            }
        }
        self.nodes(7);
        self.insert_node(key, value)
    }

    #[inline(always)]
    fn insert_node(&mut self, key: impl AsRef<str> + Into<TagString>, value: Tag) -> Option<Tag> {
        let Body::Owned(v) = &mut self.0 else {
            return None;
        };
        if let Some((_, old)) = seek(v, key.as_ref()).and_then(|at| v.get_mut(at)) {
            return Some(mem::replace(old, value));
        }
        v.push((NO_TEXT, value));
        if let Some((name, _)) = v.last_mut() {
            if key.as_ref().len() <= SHORT_TEXT {
                name.set_short(key.as_ref().as_bytes());
            } else {
                *name = key.into();
            }
        }
        None
    }

    pub fn get_or_insert_with(&mut self, key: &str, make: impl FnOnce() -> Tag) -> &mut Tag {
        let v = self.entries_mut();
        let at = seek(v, key).unwrap_or(v.len());
        let mut before = 0..at;
        let held = v.extract_if(.., |_| before.next().is_none()).next();
        let entry = v.insert_mut(at, held.unwrap_or_else(|| (key.into(), make())));
        &mut entry.1
    }

    pub fn remove(&mut self, key: &str) -> Option<Tag> {
        if let Body::Encoded(e) = &mut self.0 {
            let p = place_of(e, &wire_key(key))?;
            let old = tag_at(e, p)?;
            e.splice(p.start, p.end, p.slot..p.slot + p.slots, &[]);
            return Some(old);
        }
        let v = self.entries_mut();
        let at = seek(v, key)?;
        let mut before = 0..at;
        let (_, tag) = v.extract_if(.., |_| before.next().is_none()).next()?;
        Some(tag)
    }

    pub fn rename_keys(&mut self, mut rename: impl FnMut(&str, &mut Tag) -> Option<TagString>) {
        let v = self.entries_mut();
        let mut renamed = false;
        for (key, tag) in v.iter_mut() {
            if let Some(name) = rename(key, tag) {
                *key = name;
                renamed = true;
            }
        }
        if renamed {
            *v = unite_repeated_keys(mem::take(v));
        }
    }

    pub fn merge(&mut self, source: &Self) {
        let mut pending = alloc::vec![(self, source.view())];
        while let Some((target, source)) = pending.pop() {
            if target.is_empty() {
                *target = source.to_compound();
                continue;
            }
            let v = target.entries_mut();
            let mut shared = Vec::new();
            for (key, value) in source.iter() {
                match seek(v, &key.as_str()).and_then(|at| Some((at, v.get_mut(at)?))) {
                    Some((at, (_, held))) => match (held, value) {
                        (Tag::Compound(_), TagRef::Compound(value)) => shared.push((at, value)),
                        (held, value) => *held = value.to_tag(),
                    },
                    None => v.push((key.into(), value.to_tag())),
                }
            }
            shared.sort_unstable_by_key(|(at, _)| *at);
            let mut shared = shared.into_iter().peekable();
            for (at, (_, held)) in v.iter_mut().enumerate() {
                if let Tag::Compound(held) = held
                    && let Some((_, value)) = shared.next_if(|(shared, _)| *shared == at)
                {
                    pending.push((held, value));
                }
            }
        }
    }

    pub fn clear(&mut self) {
        match &mut self.0 {
            Body::Owned(v) => v.clear(),
            Body::Encoded(_) => *self = Self::new(),
        }
    }

    pub fn shrink_to_fit(&mut self) {
        match &mut self.0 {
            Body::Owned(v) => v.shrink_to_fit(),
            Body::Encoded(e) => {
                let (payload, slots, levels) = e.parts();
                if e.0.len() > Encoded::size(payload.len(), slots.len()) {
                    *e = Encoded::new(payload, slots, levels, 0);
                }
            }
        }
    }
}

#[cold]
#[inline(never)]
fn copied(block: &Encoded, kind: Kind, taken: Head) -> Tag {
    build(Container::part(block, taken).view(kind), taken.levels)
}

#[inline(never)]
fn other(container: Container<'_>, mut child: Child, levels: u32) -> Tag {
    match decode::<false>(container, &mut child) {
        Some(TagRef::List(_)) => build(container.inside(child).view(Kind::List), levels),
        Some(TagRef::Compound(_)) => build(container.inside(child).view(Kind::Compound), levels),
        leaf => leaf.map_or(Tag::Byte(0), TagRef::to_tag),
    }
}

#[inline(never)]
fn open(e: Encoded, room: usize) -> Vec<Node> {
    let head = e.head();
    let levels = lower(head.levels);
    let plain = levels & RARE == 0;
    let size = head.length as usize;
    let container = Container::of(&e);
    let mut members = container.members();
    let mut out = Vec::with_capacity(if size <= OPENED {
        room
    } else {
        members.clone().count() + 2
    });
    let mut large: Option<(usize, Kind, Head)> = None;
    while let Some((key, mut child)) = members.head()
        && let Some(next) = container.after(child)
    {
        out.push((NO_TEXT, Tag::Byte(0)));
        let Some((name, tag)) = out.last_mut() else {
            break;
        };
        set_text(name, &e.0, child.value - key.len(), key.len(), plain);
        let length = next.value - child.value;
        match child.id {
            INT_ID => *tag = Tag::Int(i32::from_be_bytes(taken(container, &mut child))),
            BYTE_ID => *tag = Tag::Byte(i8::from_be_bytes(taken(container, &mut child))),
            LONG_ID => *tag = Tag::Long(i64::from_be_bytes(taken(container, &mut child))),
            DOUBLE_ID => *tag = Tag::Double(f64::from_be_bytes(taken(container, &mut child))),
            STRING_ID => {
                *tag = Tag::String(NO_TEXT);
                if let Tag::String(text) = tag {
                    set_text(text, &e.0, child.value + 2, length - 2, plain);
                }
            }
            LIST_ID | COMPOUND_ID if length > size / 2 || (size <= OPENED && large.is_none()) => {
                let kind = if child.id == LIST_ID {
                    Kind::List
                } else {
                    Kind::Compound
                };
                let part = Head {
                    start: child.value as u32,
                    slots: child.slot as u32 + 8,
                    levels,
                    length: length as u32,
                    count: (((next.slot - child.slot) / 8).saturating_sub(1)) as u32,
                };
                if let Some((before, kind, part)) = large.replace((out.len() - 1, kind, part))
                    && let Some((_, tag)) = out.get_mut(before)
                {
                    *tag = copied(&e, kind, part);
                }
            }
            _ => *tag = other(container, child, levels),
        }
        members.next = next;
    }
    if let Some((i, kind, head)) = large {
        let mut child = e;
        child.set_head(head);
        if let Some((_, tag)) = out.get_mut(i) {
            *tag = if kind == Kind::List {
                Tag::List(List(Items::Encoded(child)))
            } else {
                Tag::Compound(Compound(Body::Encoded(child)))
            };
        }
    }
    out
}

#[inline(always)]
fn taken<const N: usize>(container: Container<'_>, child: &mut Child) -> [u8; N] {
    container.take(child).unwrap_or([0; N])
}

#[inline(never)]
fn owned_value<'t>(v: &'t [Node], key: &str) -> Option<&'t Tag> {
    v.get(seek(v, key)?).map(|(_, tag)| tag)
}

impl<'t> CompoundRef<'t> {
    #[inline]
    #[must_use]
    pub fn len(self) -> usize {
        self.iter().len()
    }

    #[inline]
    #[must_use]
    pub fn is_empty(self) -> bool {
        match self.0 {
            CompoundForm::Encoded(c) => c.members().head().is_none(),
            CompoundForm::Owned(v) => v.is_empty(),
        }
    }

    #[inline]
    #[must_use]
    pub fn contains_key(self, key: &str) -> bool {
        self.get(key).is_some()
    }

    #[inline(always)]
    #[must_use]
    pub fn get(self, key: &str) -> Option<TagRef<'t>> {
        match self.0 {
            CompoundForm::Encoded(c) => decode::<false>(c, &mut c.find(key)?),
            CompoundForm::Owned(v) => owned_value(v, key).map(Tag::view),
        }
    }

    #[inline(always)]
    #[must_use]
    pub fn get_list(self, key: &str) -> Option<ListRef<'t>> {
        match self.0 {
            CompoundForm::Encoded(c) => {
                let child = c.find(key).filter(|child| child.id == LIST_ID)?;
                Some(ListRef(ListForm::Encoded(c.inside(child))))
            }
            CompoundForm::Owned(v) => match owned_value(v, key) {
                Some(Tag::List(l)) => Some(l.view()),
                _ => None,
            },
        }
    }

    #[inline(always)]
    #[must_use]
    pub fn get_compound(self, key: &str) -> Option<Self> {
        match self.0 {
            CompoundForm::Encoded(c) => {
                let child = c.find(key).filter(|child| child.id == COMPOUND_ID)?;
                Some(Self(CompoundForm::Encoded(c.inside(child))))
            }
            CompoundForm::Owned(v) => match owned_value(v, key) {
                Some(Tag::Compound(c)) => Some(c.view()),
                _ => None,
            },
        }
    }

    #[inline]
    #[must_use]
    pub fn get_str(self, key: &str) -> Option<Cow<'t, str>> {
        self.get(key)?.as_str().map(TextRef::as_str)
    }

    #[must_use]
    pub fn levels(self) -> u32 {
        levels(TagRef::Compound(self))
    }

    #[inline]
    pub fn iter(self) -> impl ExactSizeIterator<Item = (TextRef<'t>, TagRef<'t>)> {
        match self.0 {
            CompoundForm::Encoded(c) => Either::Left(EncodedEntries(c.members())),
            CompoundForm::Owned(v) => Either::Right(v.iter().map(|(k, t)| (k.into(), t.view()))),
        }
    }

    #[must_use]
    pub fn to_compound(self) -> Compound {
        Compound(match self.0 {
            CompoundForm::Encoded(c) => Body::Encoded(copy_of(c.view(Kind::Compound))),
            CompoundForm::Owned(v) => Body::Owned(v.to_vec()),
        })
    }

    fn is_wrapper(self) -> bool {
        match self.0 {
            CompoundForm::Encoded(c) => is_wrapper(c.view(Kind::Compound)),
            CompoundForm::Owned(v) => matches!(v, [(key, _)] if key.bytes().is_empty()),
        }
    }
}

impl<'t> From<&'t Compound> for CompoundRef<'t> {
    #[inline]
    fn from(compound: &'t Compound) -> Self {
        compound.view()
    }
}

impl<K: Into<TagString>> FromIterator<(K, Tag)> for Compound {
    fn from_iter<T: IntoIterator<Item = (K, Tag)>>(entries: T) -> Self {
        let entries = entries.into_iter().map(|(key, tag)| (key.into(), tag));
        Self(Body::Owned(unite_repeated_keys(entries.collect())))
    }
}

impl IntoIterator for Compound {
    type Item = (TagString, Tag);
    type IntoIter = IntoIter<(TagString, Tag)>;

    fn into_iter(mut self) -> Self::IntoIter {
        mem::take(self.entries_mut()).into_iter()
    }
}

impl<K: Into<TagString>> Extend<(K, Tag)> for Compound {
    fn extend<T: IntoIterator<Item = (K, Tag)>>(&mut self, entries: T) {
        let v = self.entries_mut();
        v.extend(entries.into_iter().map(|(key, tag)| (key.into(), tag)));
        *v = unite_repeated_keys(mem::take(v));
    }
}

impl AsRef<Self> for Compound {
    fn as_ref(&self) -> &Self {
        self
    }
}

#[inline(never)]
fn digest_leaf(t: TagRef<'_>) -> u64 {
    let kind = t.kind().id().into();
    match t {
        TagRef::Byte(x) => mix(kind, x as u64),
        TagRef::Short(x) => mix(kind, x as u64),
        TagRef::Int(x) => mix(kind, x as u64),
        TagRef::Long(x) => mix(kind, x as u64),
        TagRef::Float(x) => mix(kind, float_identity(x).into()),
        TagRef::Double(x) => mix(kind, double_identity(x)),
        TagRef::ByteArray(x) => digest_bytes(kind, x),
        TagRef::String(x) => digest_bytes(kind, &x.utf8()),
        TagRef::IntArray(x) => digest_bytes(kind, x.as_chunks().as_flattened()),
        TagRef::LongArray(x) => digest_bytes(kind, x.as_chunks().as_flattened()),
        TagRef::List(_) | TagRef::Compound(_) => kind,
    }
}

fn digest(t: TagRef<'_>) -> u64 {
    let seed = u64::from(t.kind().id());
    match t {
        TagRef::List(l) => l.iter().fold(seed, |h, t| mix(h, digest(t))),
        TagRef::Compound(c) => c.iter().fold(seed, |h, (k, t)| {
            h.wrapping_add(mix(digest_bytes(0, &k.utf8()), digest(t)))
        }),
        leaf => digest_leaf(leaf),
    }
}

fn same_payload(a: Container<'_>, b: Container<'_>, kind: Kind) -> bool {
    a.view(kind).encoded().payload() == b.view(kind).encoded().payload()
}

fn same(a: TagRef<'_>, b: TagRef<'_>) -> bool {
    match (a, b) {
        (TagRef::Compound(a), TagRef::Compound(b)) => same_compound(a, b),
        (TagRef::List(a), TagRef::List(b)) => {
            if let (ListForm::Encoded(a), ListForm::Encoded(b)) = (a.0, b.0)
                && same_payload(a, b, Kind::List)
            {
                return true;
            }
            a.len() == b.len() && a.iter().zip(b.iter()).all(|(x, y)| same(x, y))
        }
        (TagRef::Byte(a), TagRef::Byte(b)) => a == b,
        (TagRef::Short(a), TagRef::Short(b)) => a == b,
        (TagRef::Int(a), TagRef::Int(b)) => a == b,
        (TagRef::Long(a), TagRef::Long(b)) => a == b,
        (TagRef::Float(a), TagRef::Float(b)) => float_identity(a) == float_identity(b),
        (TagRef::Double(a), TagRef::Double(b)) => double_identity(a) == double_identity(b),
        (TagRef::String(a), TagRef::String(b)) => a == b,
        (TagRef::ByteArray(a), TagRef::ByteArray(b)) => a == b,
        (TagRef::IntArray(a), TagRef::IntArray(b)) => a == b,
        (TagRef::LongArray(a), TagRef::LongArray(b)) => a == b,
        _ => false,
    }
}

fn same_compound(a: CompoundRef<'_>, b: CompoundRef<'_>) -> bool {
    if let (CompoundForm::Encoded(a), CompoundForm::Encoded(b)) = (a.0, b.0)
        && same_payload(a, b, Kind::Compound)
    {
        return true;
    }
    let (mut left, mut right) = (a.iter(), b.iter());
    loop {
        match (left.next(), right.next()) {
            (None, None) => return true,
            (Some((k, x)), Some((l, y))) if k == l => {
                if !same(x, y) {
                    return false;
                }
            }
            (Some(x), Some(y)) => {
                let left = by_key(iter::once(x).chain(left));
                let right = by_key(iter::once(y).chain(right));
                return left.len() == right.len()
                    && left
                        .iter()
                        .zip(&right)
                        .all(|(x, y)| x.0 == y.0 && same(x.1, y.1));
            }
            _ => return false,
        }
    }
}

#[cold]
fn by_key<'t>(
    entries: impl Iterator<Item = (TextRef<'t>, TagRef<'t>)>,
) -> Vec<(Cow<'t, [u8]>, TagRef<'t>)> {
    let mut entries: Vec<_> = entries.map(|(k, t)| (k.utf8(), t)).collect();
    entries.sort_unstable_by(|a, b| a.0.cmp(&b.0));
    entries
}

impl PartialEq for Tag {
    fn eq(&self, other: &Self) -> bool {
        same(self.view(), other.view())
    }
}

impl Eq for Tag {}

impl Hash for Tag {
    fn hash<H: Hasher>(&self, state: &mut H) {
        state.write_u64(digest(self.view()));
    }
}

impl fmt::Debug for Tag {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.view().fmt(formatter)
    }
}

impl PartialEq for TagRef<'_> {
    fn eq(&self, other: &Self) -> bool {
        same(*self, *other)
    }
}

impl Eq for TagRef<'_> {}

macro_rules! container_traits {
    ($owned:ident, $view:ident, $entries:ident) => {
        impl PartialEq for $owned {
            fn eq(&self, other: &Self) -> bool {
                self.view() == other.view()
            }
        }

        impl Eq for $owned {}

        impl Hash for $owned {
            fn hash<H: Hasher>(&self, state: &mut H) {
                state.write_u64(digest(TagRef::$owned(self.view())));
            }
        }

        impl fmt::Debug for $owned {
            fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                self.view().fmt(formatter)
            }
        }

        impl PartialEq for $view<'_> {
            fn eq(&self, other: &Self) -> bool {
                same(TagRef::$owned(*self), TagRef::$owned(*other))
            }
        }

        impl Eq for $view<'_> {}

        impl fmt::Debug for $view<'_> {
            fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.$entries().entries(self.iter()).finish()
            }
        }
    };
}

container_traits!(List, ListRef, debug_list);
container_traits!(Compound, CompoundRef, debug_map);

impl From<&str> for Tag {
    fn from(value: &str) -> Self {
        Self::String(value.into())
    }
}

macro_rules! tag_from {
    ($($source:ty => $variant:ident),* $(,)?) => {$(
        impl From<$source> for Tag {
            fn from(value: $source) -> Self {
                Self::$variant(value.into())
            }
        }
    )*};
}

tag_from! {
    i8 => Byte,
    i16 => Short,
    i32 => Int,
    i64 => Long,
    String => String,
    &String => String,
    TagString => String,
    TextRef<'_> => String,
    Vec<Tag> => List,
    List => List,
    Compound => Compound,
    Box<[u8]> => ByteArray,
    Vec<i32> => IntArray,
    IntArray => IntArray,
    Vec<i64> => LongArray,
    LongArray => LongArray,
}

impl From<Number> for Tag {
    fn from(value: Number) -> Self {
        match value {
            Number::Byte(value) => Self::Byte(value),
            Number::Short(value) => Self::Short(value),
            Number::Int(value) => Self::Int(value),
            Number::Long(value) => Self::Long(value),
            Number::Float(value) => Self::float(value),
            Number::Double(value) => Self::double(value),
        }
    }
}

impl From<f32> for Tag {
    fn from(value: f32) -> Self {
        Self::float(value)
    }
}

impl From<f64> for Tag {
    fn from(value: f64) -> Self {
        Self::double(value)
    }
}

impl From<bool> for Tag {
    fn from(value: bool) -> Self {
        Self::Byte(i8::from(value))
    }
}

impl Encode for Compound {
    fn encode(&self, out: &mut impl Sink) -> mcrs_minecraft_wire::Result<()> {
        out.put(&[COMPOUND_ID]);
        Ok(put_body(&mut SinkOutput(out), self, 0)?)
    }
}

impl Encode for Tag {
    fn encode(&self, out: &mut impl Sink) -> mcrs_minecraft_wire::Result<()> {
        out.put(&[self.kind().id()]);
        Ok(put(&mut SinkOutput(out), self, 0)?)
    }
}

impl Decode<'_> for Compound {
    fn decode(input: &mut &[u8]) -> mcrs_minecraft_wire::Result<Self> {
        let mut rest = *input;
        let Tag::Compound(compound) = Tag::decode(&mut rest)? else {
            let id = input.first().copied().unwrap_or(END_ID);
            return Err(crate::Error::NoRootCompound(id).into());
        };
        *input = rest;
        Ok(compound)
    }
}

impl Decode<'_> for Tag {
    fn decode(input: &mut &[u8]) -> mcrs_minecraft_wire::Result<Self> {
        Ok(Self::read(
            input,
            &mut Budget::unlimited(),
            &mut Index::default(),
        )?)
    }
}

#[inline(always)]
fn encoded(
    out: &mut impl Output,
    encoded: &Encoded,
    kind: Kind,
    depth: u32,
) -> Result<(), WriteError> {
    let (payload, _, levels) = encoded.parts();
    if depth + (levels & !RARE) > MAX_DEPTH {
        check_level(depth + EncodedTag::from_parts(kind, payload).levels())?;
    }
    out.reserve_bytes(payload.len());
    for part in payload.chunks(NO_STRING_MOVE) {
        out.put_bytes(part);
    }
    Ok(())
}

#[inline(always)]
fn put(out: &mut impl Output, tag: &Tag, depth: u32) -> Result<(), WriteError> {
    match tag {
        Tag::Byte(v) => out.put_bytes(&v.to_be_bytes()),
        Tag::Short(v) => out.put_bytes(&v.to_be_bytes()),
        Tag::Int(v) => out.put_bytes(&v.to_be_bytes()),
        Tag::Long(v) => out.put_bytes(&v.to_be_bytes()),
        Tag::Float(v) => out.put_bytes(&positive_zero_f32(*v).to_be_bytes()),
        Tag::Double(v) => out.put_bytes(&positive_zero_f64(*v).to_be_bytes()),
        Tag::String(v) => put_text::<0, 25>(out, v, [])?,
        Tag::ByteArray(v) => array(out, v, 1)?,
        Tag::IntArray(v) => array(out, v.view().as_chunks().as_flattened(), 4)?,
        Tag::LongArray(v) => array(out, v.view().as_chunks().as_flattened(), 8)?,
        Tag::List(List(Items::Encoded(e))) => encoded(out, e, Kind::List, depth)?,
        Tag::List(List(Items::Owned(v))) => put_list(out, v, depth)?,
        Tag::List(List(Items::Patched(p))) => put_patched(out, p, depth)?,
        Tag::Compound(compound) => put_body(out, compound, depth)?,
    }
    Ok(())
}

#[inline(always)]
fn put_body(out: &mut impl Output, compound: &Compound, depth: u32) -> Result<(), WriteError> {
    match &compound.0 {
        Body::Encoded(e) => encoded(out, e, Kind::Compound, depth),
        Body::Owned(v) => put_compound(out, v, depth),
    }
}

fn put_ref(out: &mut impl Output, tag: TagRef<'_>) -> Result<(), WriteError> {
    match tag {
        TagRef::List(ListRef(ListForm::Encoded(c)))
        | TagRef::Compound(CompoundRef(CompoundForm::Encoded(c))) => {
            out.put_bytes(c.view(tag.kind()).encoded().payload());
            Ok(())
        }
        TagRef::List(ListRef(ListForm::Owned(v))) => put_list(out, v, 0),
        TagRef::List(ListRef(ListForm::Patched(p))) => put_patched(out, p, 0),
        TagRef::Compound(CompoundRef(CompoundForm::Owned(v))) => put_compound(out, v, 0),
        TagRef::String(text) => put_string(out, &text.as_str()),
        TagRef::ByteArray(v) => array(out, v, 1),
        TagRef::IntArray(v) => array(out, v.as_chunks().as_flattened(), 4),
        TagRef::LongArray(v) => array(out, v.as_chunks().as_flattened(), 8),
        number => put(out, &number.to_tag(), 0),
    }
}

fn wrapper(tag: &Tag) -> bool {
    tag.as_compound()
        .is_some_and(|compound| compound.view().is_wrapper())
}

#[inline(never)]
fn put_patched(out: &mut impl Output, patched: &Patched, depth: u32) -> Result<(), WriteError> {
    let (payload, _, levels) = patched.base.parts();
    let kind = payload.first().copied().unwrap_or_default();
    if depth + (levels & !RARE) > MAX_DEPTH
        || patched
            .edits
            .iter()
            .any(|e| e.tag.kind().id() != kind || wrapper(&e.tag))
    {
        return put_list(out, &open_list(&patched.base, patched.edits.clone()), depth);
    }
    let mut from = 0;
    for e in &patched.edits {
        out.put_bytes(payload.get(from..e.start as usize).unwrap_or_default());
        put(out, &e.tag, depth + 1)?;
        from = e.end as usize;
    }
    out.put_bytes(payload.get(from..).unwrap_or_default());
    Ok(())
}

#[inline(never)]
fn put_list(out: &mut impl Output, items: &[Tag], depth: u32) -> Result<(), WriteError> {
    check_level(depth + 1)?;
    let first = items.first().map_or(END_ID, |tag| tag.kind().id());
    let mixed = items.iter().any(|tag| tag.kind().id() != first);
    let [a, b, c, d] = count(items.len())?;
    out.put_bytes(&[if mixed { COMPOUND_ID } else { first }, a, b, c, d]);
    for tag in items {
        if (mixed && tag.kind() != Kind::Compound) || wrapper(tag) {
            check_level(depth + 2)?;
            out.put_bytes(&[tag.kind().id(), 0, 0]);
            put(out, tag, depth + 2)?;
            out.put_bytes(&[END_ID]);
        } else {
            put(out, tag, depth + 1)?;
        }
    }
    Ok(())
}

#[inline(never)]
fn put_compound(out: &mut impl Output, nodes: &[Node], depth: u32) -> Result<(), WriteError> {
    check_level(depth + 1)?;
    for (key, tag) in nodes {
        put_text::<1, 26>(out, key, [tag.kind().id()])?;
        put(out, tag, depth + 1)?;
    }
    out.put_bytes(&[END_ID]);
    Ok(())
}
