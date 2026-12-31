use crate::big_endian::BigEndian;
use crate::budget::Budget;
use crate::check::{Index, Slot, pass};
use crate::encoded_tag::{EncodedTag, NetworkTag, file_name};
use crate::error::ReadError;
use crate::kind::Kind;
use crate::payload::{Extent, extent, list_head, root_kind, take_array, text_length};
use crate::string::StrRef;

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
            Kind::Float => {
                let value = f32::from_be_bytes(number(payload));
                Content::Float(if value == 0.0 { 0.0 } else { value })
            }
            Kind::Double => {
                let value = f64::from_be_bytes(number(payload));
                Content::Double(if value == 0.0 { 0.0 } else { value })
            }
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
            slots: container.slots,
        }
    }

    #[inline(always)]
    fn value(&mut self, kind: Kind) -> Option<TagView<'i, 'a>> {
        let (length, slots) = match extent(kind, self.rest)? {
            Extent::Indexed => {
                let (&first, inside) = self.slots.split_first()?;
                let (own, after) = inside.split_at_checked(first.inner())?;
                self.slots = after;
                (first.length(), own)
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
        Entries(Children::of(self.0, self.0.payload))
    }
}

struct Entries<'i, 'a>(Children<'i, 'a>);

impl<'i, 'a> Iterator for Entries<'i, 'a> {
    type Item = Entry<'i, 'a>;

    #[inline(always)]
    fn next(&mut self) -> Option<Self::Item> {
        let &[id, high, low, ref rest @ ..] = self.0.rest else {
            return None;
        };
        self.0.rest = rest;
        let key = StrRef::new(self.0.rest.split_off(..text_length(high, low))?);
        let value = self.0.value(Kind::from_id(id)?)?;
        Some(Entry { key, value })
    }
}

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

struct Elements<'i, 'a> {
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

#[inline(always)]
fn unwrapped<'i, 'a>(element: TagView<'i, 'a>) -> TagView<'i, 'a> {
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
