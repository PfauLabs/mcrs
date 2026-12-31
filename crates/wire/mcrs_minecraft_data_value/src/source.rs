use std::borrow::Cow;
use std::slice;

use mcrs_minecraft_nbt::{TagRef, TextRef};

use crate::json::Json;
use crate::node::{Format, Node};

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Element {
    Byte(i8),
    Int(i32),
    Long(i64),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Source<'a> {
    Json(&'a Json),
    Nbt(TagRef<'a>),
    ArrayElement(Element),
    Rest(&'a [Entry<'a>], Format),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Hidden<'a> {
    pub(crate) key: &'static str,
    pub(crate) outer: Option<&'a Self>,
}

impl Hidden<'_> {
    pub(crate) fn hides(&self, key: &str) -> bool {
        self.key == key || self.outer.is_some_and(|outer| outer.hides(key))
    }
}

impl<'a> Source<'a> {
    pub(crate) fn of(node: &'a Node) -> Self {
        match node {
            Node::Json(json) => Self::Json(json),
            Node::Nbt(tag) => Self::Nbt(tag.view()),
        }
    }

    pub(crate) fn is_null(self) -> bool {
        matches!(self, Self::Json(Json::Null) | Self::Nbt(TagRef::End))
    }
}

pub(crate) type Entry<'a> = (Cow<'a, str>, Source<'a>);

pub(crate) enum EntryIter<'a, N> {
    Json(slice::Iter<'a, (String, Json)>, Option<&'a Hidden<'a>>),
    Nbt(N, Option<&'a Hidden<'a>>),
    Rest(slice::Iter<'a, Entry<'a>>, Option<&'a Hidden<'a>>),
}

fn visible<'a>(
    mut entries: impl Iterator<Item = Entry<'a>>,
    hidden: Option<&Hidden<'_>>,
) -> Option<Entry<'a>> {
    entries.find(|(key, _)| !hidden.is_some_and(|hidden| hidden.hides(key)))
}

impl<'a, N> Iterator for EntryIter<'a, N>
where
    N: ExactSizeIterator<Item = (TextRef<'a>, TagRef<'a>)>,
{
    type Item = Entry<'a>;

    fn next(&mut self) -> Option<Entry<'a>> {
        match self {
            Self::Json(entries, hidden) => visible(
                entries.map(|(key, value)| (key.into(), Source::Json(value))),
                *hidden,
            ),
            Self::Nbt(entries, hidden) => visible(
                entries.map(|(key, tag)| (key.as_str(), Source::Nbt(tag))),
                *hidden,
            ),
            Self::Rest(entries, hidden) => visible(entries.cloned(), *hidden),
        }
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let (most, hidden) = match self {
            Self::Json(entries, hidden) => (entries.len(), hidden.is_some()),
            Self::Nbt(entries, hidden) => (entries.len(), hidden.is_some()),
            Self::Rest(entries, hidden) => (entries.len(), hidden.is_some()),
        };
        (if hidden { 0 } else { most }, Some(most))
    }
}

pub(crate) enum Items<'a, N> {
    Json(slice::Iter<'a, Json>),
    Nbt(N),
    Bytes(slice::Iter<'a, u8>),
    Ints(slice::Iter<'a, [u8; 4]>),
    Longs(slice::Iter<'a, [u8; 8]>),
}

impl<'a, N: ExactSizeIterator<Item = TagRef<'a>>> Iterator for Items<'a, N> {
    type Item = Source<'a>;

    fn next(&mut self) -> Option<Self::Item> {
        let element = match self {
            Self::Json(items) => Source::Json(items.next()?),
            Self::Nbt(items) => Source::Nbt(items.next()?),
            Self::Bytes(bytes) => Source::ArrayElement(Element::Byte(bytes.next()?.cast_signed())),
            Self::Ints(values) => {
                Source::ArrayElement(Element::Int(i32::from_be_bytes(*values.next()?)))
            }
            Self::Longs(values) => {
                Source::ArrayElement(Element::Long(i64::from_be_bytes(*values.next()?)))
            }
        };
        Some(element)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        match self {
            Self::Json(items) => items.size_hint(),
            Self::Nbt(items) => items.size_hint(),
            Self::Bytes(bytes) => bytes.size_hint(),
            Self::Ints(values) => values.size_hint(),
            Self::Longs(values) => values.size_hint(),
        }
    }
}

impl<'a, N: ExactSizeIterator<Item = TagRef<'a>>> ExactSizeIterator for Items<'a, N> {}
