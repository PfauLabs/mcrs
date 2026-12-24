use std::vec;

use mcrs_minecraft_nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_nbt_serde::NumberTag;
use serde::de::value::MapAccessDeserializer;
use serde::de::{Error as _, MapAccess};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::json::Json;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Format {
    Json,
    Nbt,
}

impl Format {
    pub(crate) fn of<'de, D: Deserializer<'de>>(deserializer: &D) -> Self {
        if deserializer.is_human_readable() {
            Self::Json
        } else {
            Self::Nbt
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Node {
    Json(Json),
    Nbt(NbtTag),
}

impl Node {
    pub(crate) fn hold<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let node = match Format::of(&deserializer) {
            Format::Json => Self::Json(Json::deserialize(deserializer)?),
            Format::Nbt => Self::Nbt(Deserialize::deserialize(deserializer)?),
        };
        if node.is_null() {
            Err(D::Error::custom("null is not a value"))
        } else {
            Ok(node)
        }
    }

    pub(crate) fn hold_map<'de, A: MapAccess<'de>>(
        map: A,
        format: Format,
    ) -> Result<Self, A::Error> {
        let map = MapAccessDeserializer::new(map);
        Ok(match format {
            Format::Json => Self::Json(Json::deserialize(map)?),
            Format::Nbt => Self::Nbt(NbtTag::Compound(NbtCompound::deserialize(map)?)),
        })
    }

    pub(crate) fn format(&self) -> Format {
        match self {
            Self::Json(_) => Format::Json,
            Self::Nbt(_) => Format::Nbt,
        }
    }

    pub(crate) fn is_null(&self) -> bool {
        matches!(self, Self::Json(Json::Null) | Self::Nbt(NbtTag::End))
    }

    pub(crate) fn into_entries(self) -> Result<Vec<(String, Self)>, Self> {
        match self {
            Self::Json(Json::Map(entries)) => Ok(entries
                .into_iter()
                .map(|(key, value)| (key, Self::Json(value)))
                .collect()),
            Self::Nbt(NbtTag::Compound(compound)) => Ok(compound
                .into_iter()
                .map(|(key, value)| (key, Self::Nbt(value)))
                .collect()),
            other => Err(other),
        }
    }

    pub(crate) fn number(&self) -> Option<NumberTag> {
        match self {
            Self::Json(_) => None,
            Self::Nbt(tag) => NumberTag::of(tag),
        }
    }

    pub(crate) fn take(&mut self, key: &str) -> Option<Self> {
        match self {
            Self::Json(Json::Map(entries)) => take_entry(entries, key).map(Self::Json),
            Self::Nbt(NbtTag::Compound(compound)) => {
                take_entry(&mut compound.child_tags, key).map(Self::Nbt)
            }
            _ => None,
        }
    }

    pub(crate) fn insert(&mut self, key: &str, text: &str) {
        self.take(key);
        let (key, text) = (key.to_owned(), text.to_owned());
        match self {
            Self::Json(Json::Map(entries)) => entries.push((key, Json::String(text))),
            Self::Nbt(NbtTag::Compound(compound)) => {
                compound.child_tags.push((key, NbtTag::String(text)));
            }
            _ => {}
        }
    }
}

pub(crate) enum NodeItems {
    Json(vec::IntoIter<Json>),
    Tags(vec::IntoIter<NbtTag>),
    Bytes(vec::IntoIter<u8>),
    Ints(vec::IntoIter<i32>),
    Longs(vec::IntoIter<i64>),
}

impl Iterator for NodeItems {
    type Item = Node;

    fn next(&mut self) -> Option<Node> {
        match self {
            Self::Json(items) => items.next().map(Node::Json),
            Self::Tags(items) => items.next().map(Node::Nbt),
            Self::Bytes(items) => {
                (items.next()).map(|byte| Node::Nbt(NbtTag::Byte(byte.cast_signed())))
            }
            Self::Ints(items) => items.next().map(|value| Node::Nbt(NbtTag::Int(value))),
            Self::Longs(items) => items.next().map(|value| Node::Nbt(NbtTag::Long(value))),
        }
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        match self {
            Self::Json(items) => items.size_hint(),
            Self::Tags(items) => items.size_hint(),
            Self::Bytes(items) => items.size_hint(),
            Self::Ints(items) => items.size_hint(),
            Self::Longs(items) => items.size_hint(),
        }
    }
}

impl ExactSizeIterator for NodeItems {}

pub(crate) enum NodeEntries {
    Json(vec::IntoIter<(String, Json)>),
    Tags(vec::IntoIter<(String, NbtTag)>),
    Nodes(vec::IntoIter<(String, Node)>),
}

impl Iterator for NodeEntries {
    type Item = (String, Node);

    fn next(&mut self) -> Option<(String, Node)> {
        match self {
            Self::Json(entries) => entries.next().map(|(key, value)| (key, Node::Json(value))),
            Self::Tags(entries) => entries.next().map(|(key, tag)| (key, Node::Nbt(tag))),
            Self::Nodes(entries) => entries.next(),
        }
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        match self {
            Self::Json(entries) => entries.size_hint(),
            Self::Tags(entries) => entries.size_hint(),
            Self::Nodes(entries) => entries.size_hint(),
        }
    }
}

impl ExactSizeIterator for NodeEntries {}

fn take_entry<V>(entries: &mut Vec<(String, V)>, key: &str) -> Option<V> {
    let mut taken = entries.extract_if(.., |(name, _)| name == key);
    taken.next().map(|(_, value)| value)
}

impl Serialize for Node {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Json(json) => json.serialize(serializer),
            Self::Nbt(tag) => Serialize::serialize(tag, serializer),
        }
    }
}
