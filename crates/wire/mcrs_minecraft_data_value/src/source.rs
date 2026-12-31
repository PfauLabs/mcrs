use std::{slice, vec};

use mcrs_minecraft_nbt::NbtTag;
use mcrs_minecraft_nbt::TagString;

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
    Nbt(&'a NbtTag),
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
            Node::Nbt(tag) => Self::Nbt(tag),
        }
    }

    pub(crate) fn is_null(self) -> bool {
        matches!(self, Self::Json(Json::Null) | Self::Nbt(NbtTag::End))
    }
}

pub(crate) type Entry<'a> = (&'a str, Source<'a>);

pub(crate) enum EntryIter<'a> {
    Json(slice::Iter<'a, (String, Json)>, Option<&'a Hidden<'a>>),
    Nbt(slice::Iter<'a, (TagString, NbtTag)>, Option<&'a Hidden<'a>>),
    Rest(slice::Iter<'a, Entry<'a>>, Option<&'a Hidden<'a>>),
    Taken(vec::IntoIter<Entry<'a>>),
}

fn visible<'a, K: AsRef<str>, V>(
    entries: &mut slice::Iter<'a, (K, V)>,
    hidden: Option<&Hidden<'_>>,
) -> Option<&'a (K, V)> {
    entries.find(|(key, _)| !hidden.is_some_and(|hidden| hidden.hides(key.as_ref())))
}

impl<'a> Iterator for EntryIter<'a> {
    type Item = Entry<'a>;

    fn next(&mut self) -> Option<Entry<'a>> {
        match self {
            Self::Json(entries, hidden) => {
                visible(entries, *hidden).map(|(key, value)| (key.as_str(), Source::Json(value)))
            }
            Self::Nbt(entries, hidden) => {
                visible(entries, *hidden).map(|(key, tag)| (key.as_str(), Source::Nbt(tag)))
            }
            Self::Rest(entries, hidden) => entries
                .find(|(key, _)| !hidden.is_some_and(|hidden| hidden.hides(key)))
                .copied(),
            Self::Taken(entries) => entries.next(),
        }
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let (most, hidden) = match self {
            Self::Json(entries, hidden) => (entries.len(), hidden.is_some()),
            Self::Nbt(entries, hidden) => (entries.len(), hidden.is_some()),
            Self::Rest(entries, hidden) => (entries.len(), hidden.is_some()),
            Self::Taken(entries) => (entries.len(), false),
        };
        (if hidden { 0 } else { most }, Some(most))
    }
}

pub(crate) enum Items<'a> {
    Json(slice::Iter<'a, Json>),
    Nbt(slice::Iter<'a, NbtTag>),
    Bytes(slice::Iter<'a, u8>),
    Ints(slice::Iter<'a, [u8; 4]>),
    Longs(slice::Iter<'a, [u8; 8]>),
}

impl<'a> Iterator for Items<'a> {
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

impl ExactSizeIterator for Items<'_> {}
