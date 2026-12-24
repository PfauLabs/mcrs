use std::slice;

use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use serde::Deserialize;
use serde::de;

use crate::data_kind::DataKind;
use crate::json::Json;
use crate::node::Node;
use crate::reader::Reader;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Element {
    Byte(i8),
    Int(i32),
    Long(i64),
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Source<'a> {
    Json(&'a Json),
    Nbt(&'a NbtTag),
    ArrayElement(Element),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DataValueRef<'a>(Source<'a>);

impl<'a> DataValueRef<'a> {
    pub(crate) fn new(node: &'a Node) -> Self {
        Self(match node {
            Node::Json(json) => Source::Json(json),
            Node::Nbt(tag) => Source::Nbt(tag),
        })
    }

    pub(crate) fn to_node(self) -> Node {
        match self.0 {
            Source::Json(json) => Node::Json(json.clone()),
            Source::Nbt(tag) => Node::Nbt(tag.clone()),
            Source::ArrayElement(element) => Node::Nbt(match element {
                Element::Byte(value) => NbtTag::Byte(value),
                Element::Int(value) => NbtTag::Int(value),
                Element::Long(value) => NbtTag::Long(value),
            }),
        }
    }

    #[must_use]
    pub fn kind(self) -> DataKind {
        match self.0 {
            Source::Json(json) => match json {
                Json::Null => DataKind::Null,
                Json::Bool(_) => DataKind::Bool,
                Json::Signed(_) | Json::Unsigned(_) | Json::Float(_) => DataKind::Number,
                Json::String(_) => DataKind::String,
                Json::List(_) => DataKind::List,
                Json::Map(_) => DataKind::Map,
            },
            Source::Nbt(tag) => match tag {
                NbtTag::End => DataKind::Null,
                NbtTag::Byte(_)
                | NbtTag::Short(_)
                | NbtTag::Int(_)
                | NbtTag::Long(_)
                | NbtTag::Float(_)
                | NbtTag::Double(_) => DataKind::Number,
                NbtTag::String(_) => DataKind::String,
                NbtTag::ByteArray(_)
                | NbtTag::IntArray(_)
                | NbtTag::LongArray(_)
                | NbtTag::List(_) => DataKind::List,
                NbtTag::Compound(_) => DataKind::Map,
            },
            Source::ArrayElement(_) => DataKind::Number,
        }
    }

    pub fn read<'de, T: Deserialize<'de>, E: de::Error>(self) -> Result<T, E> {
        T::deserialize(Reader(self.to_node())).map_err(E::custom)
    }

    #[must_use]
    pub fn get(self, key: &str) -> Option<Self> {
        self.entries()?
            .filter(|(name, _)| *name == key)
            .last()
            .map(|(_, value)| value)
            .filter(|value| value.kind() != DataKind::Null)
    }

    #[must_use]
    pub fn entries(self) -> Option<impl Iterator<Item = (&'a str, Self)>> {
        let (json, nbt): (&[_], &[_]) = match self.0 {
            Source::Json(Json::Map(entries)) => (entries, &[]),
            Source::Nbt(NbtTag::Compound(compound)) => (&[], &compound.child_tags),
            _ => return None,
        };
        let json = (json.iter()).map(|(key, value)| (key.as_str(), Self(Source::Json(value))));
        let nbt = (nbt.iter()).map(|(key, tag)| (key.as_str(), Self(Source::Nbt(tag))));
        Some(json.chain(nbt))
    }

    #[must_use]
    pub fn items(self) -> Option<impl ExactSizeIterator<Item = Self>> {
        Some(match self.0 {
            Source::Json(Json::List(items)) => Items::Json(items.iter()),
            Source::Nbt(NbtTag::List(items)) => Items::Nbt(items.iter()),
            Source::Nbt(NbtTag::ByteArray(bytes)) => Items::Bytes(bytes.iter()),
            Source::Nbt(NbtTag::IntArray(values)) => Items::Ints(values.iter()),
            Source::Nbt(NbtTag::LongArray(values)) => Items::Longs(values.iter()),
            _ => return None,
        })
    }

    #[must_use]
    pub fn as_str(self) -> Option<&'a str> {
        match self.0 {
            Source::Json(Json::String(text)) | Source::Nbt(NbtTag::String(text)) => Some(text),
            _ => None,
        }
    }

    #[must_use]
    pub fn integer(self) -> Option<i64> {
        match self.0 {
            Source::Json(json) => json.integer(),
            Source::Nbt(&NbtTag::Byte(value)) => Some(value.into()),
            Source::Nbt(&NbtTag::Short(value)) => Some(value.into()),
            Source::Nbt(&NbtTag::Int(value)) => Some(value.into()),
            Source::Nbt(&NbtTag::Long(value)) => Some(value),
            Source::Nbt(_) => None,
            Source::ArrayElement(Element::Byte(value)) => Some(value.into()),
            Source::ArrayElement(Element::Int(value)) => Some(value.into()),
            Source::ArrayElement(Element::Long(value)) => Some(value),
        }
    }

    #[must_use]
    pub fn float(self) -> Option<f64> {
        match self.0 {
            Source::Json(json) => json.float(),
            Source::Nbt(&NbtTag::Float(value)) => Some(value.into()),
            Source::Nbt(&NbtTag::Double(value)) => Some(value),
            _ => self.integer().map(|value| value as f64),
        }
    }

    #[must_use]
    pub fn as_nbt(self) -> Option<&'a NbtTag> {
        match self.0 {
            Source::Nbt(tag) => Some(tag),
            Source::Json(_) | Source::ArrayElement(_) => None,
        }
    }
}

enum Items<'a> {
    Json(slice::Iter<'a, Json>),
    Nbt(slice::Iter<'a, NbtTag>),
    Bytes(slice::Iter<'a, u8>),
    Ints(slice::Iter<'a, i32>),
    Longs(slice::Iter<'a, i64>),
}

impl<'a> Iterator for Items<'a> {
    type Item = DataValueRef<'a>;

    fn next(&mut self) -> Option<Self::Item> {
        let element = match self {
            Self::Json(items) => Source::Json(items.next()?),
            Self::Nbt(items) => Source::Nbt(items.next()?),
            Self::Bytes(bytes) => Source::ArrayElement(Element::Byte(bytes.next()?.cast_signed())),
            Self::Ints(values) => Source::ArrayElement(Element::Int(*values.next()?)),
            Self::Longs(values) => Source::ArrayElement(Element::Long(*values.next()?)),
        };
        Some(DataValueRef(element))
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
