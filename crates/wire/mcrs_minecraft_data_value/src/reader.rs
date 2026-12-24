use std::iter::Enumerate;

use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_nbt_serde::tag_deserializer::TagDeserializer;
use mcrs_minecraft_nbt_serde::{ArrayAccess, NumberTag};
use serde::de::{DeserializeSeed, Error as _, IntoDeserializer, MapAccess, SeqAccess, Visitor};
use serde::{Deserializer, forward_to_deserialize_any};

use crate::chosen::Chosen;
use crate::fields::{Fields, HELD, Unread};
use crate::json::{Json, whole};
use crate::node::{Format, Node, NodeEntries, NodeItems};
use crate::read_error::ReadError;

pub(crate) struct Reader(pub(crate) Node);

struct Items(Enumerate<NodeItems>);

impl<'de> SeqAccess<'de> for Items {
    type Error = ReadError;

    fn next_element_seed<T: DeserializeSeed<'de>>(
        &mut self,
        seed: T,
    ) -> Result<Option<T::Value>, ReadError> {
        let Some((index, item)) = self.0.next() else {
            return Ok(None);
        };
        seed.deserialize(Reader(item))
            .map(Some)
            .map_err(|error| error.at_index(index))
    }

    fn size_hint(&self) -> Option<usize> {
        Some(self.0.len())
    }
}

fn visit_items<'de, V: Visitor<'de>>(items: NodeItems, visitor: V) -> Result<V::Value, ReadError> {
    let length = items.len();
    let mut access = Items(items.enumerate());
    let value = visitor.visit_seq(&mut access)?;
    match access.0.len() {
        0 => Ok(value),
        _ => Err(ReadError::invalid_length(
            length,
            &"fewer elements in sequence",
        )),
    }
}

struct Entries {
    iter: NodeEntries,
    current: Option<(String, Node)>,
}

impl<'de> MapAccess<'de> for Entries {
    type Error = ReadError;

    fn next_key_seed<K: DeserializeSeed<'de>>(
        &mut self,
        seed: K,
    ) -> Result<Option<K::Value>, ReadError> {
        self.current = self.iter.next();
        (self.current.as_ref())
            .map(|(key, _)| seed.deserialize(Key(key)))
            .transpose()
    }

    fn next_value_seed<V: DeserializeSeed<'de>>(&mut self, seed: V) -> Result<V::Value, ReadError> {
        read_entry(self.current.take(), seed)
    }

    fn size_hint(&self) -> Option<usize> {
        Some(self.iter.len())
    }
}

pub(crate) fn read_entry<'de, V: DeserializeSeed<'de>>(
    entry: Option<(String, Node)>,
    seed: V,
) -> Result<V::Value, ReadError> {
    let (key, value) = entry.ok_or_else(|| ReadError::custom("a value is read after its key"))?;
    seed.deserialize(Reader(value))
        .map_err(|error| error.at_key(key))
}

pub(crate) fn visit_entries<'de, V: Visitor<'de>>(
    entries: NodeEntries,
    visitor: V,
) -> Result<V::Value, ReadError> {
    let length = entries.len();
    let mut access = Entries {
        iter: entries,
        current: None,
    };
    let value = visitor.visit_map(&mut access)?;
    match access.iter.len() {
        0 => Ok(value),
        _ => Err(ReadError::invalid_length(length, &"fewer elements in map")),
    }
}

pub(crate) struct Key<'a>(pub(crate) &'a str);

impl<'de> Deserializer<'de> for Key<'_> {
    type Error = ReadError;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, ReadError> {
        visitor.visit_str(self.0)
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        _name: &'static str,
        visitor: V,
    ) -> Result<V::Value, ReadError> {
        visitor.visit_newtype_struct(self)
    }

    fn deserialize_enum<V: Visitor<'de>>(
        self,
        _name: &'static str,
        _variants: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, ReadError> {
        visitor.visit_enum(self.0.into_deserializer())
    }

    forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string bytes byte_buf
        option unit unit_struct seq tuple tuple_struct map struct identifier ignored_any
    }
}

macro_rules! numbers {
    ($($method:ident),* $(,)?) => {$(
        fn $method<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, ReadError> {
            match self.0.number() {
                Some(number) => Ok(number.$method(visitor)?),
                None => self.deserialize_any(visitor),
            }
        }
    )*};
}

macro_rules! integers {
    ($($method:ident),* $(,)?) => {$(
        fn $method<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, ReadError> {
            match self.0 {
                Node::Json(Json::Float(value)) => match whole(value) {
                    Some(value) => visitor.visit_i64(value),
                    None => visitor.visit_f64(value),
                },
                node => match node.number() {
                    Some(number) => Ok(number.$method(visitor)?),
                    None => Reader(node).deserialize_any(visitor),
                },
            }
        }
    )*};
}

impl<'de> Deserializer<'de> for Reader {
    type Error = ReadError;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, ReadError> {
        match self.0 {
            Node::Json(Json::Null) => visitor.visit_unit(),
            Node::Json(Json::Bool(value)) => visitor.visit_bool(value),
            Node::Json(Json::Signed(value)) => visitor.visit_i64(value),
            Node::Json(Json::Unsigned(value)) => visitor.visit_u64(value),
            Node::Json(Json::Float(value)) => visitor.visit_f64(value),
            Node::Json(Json::String(value)) => visitor.visit_string(value),
            Node::Nbt(NbtTag::String(value)) => visitor.visit_string(value),
            Node::Json(Json::List(items)) => {
                visit_items(NodeItems::Json(items.into_iter()), visitor)
            }
            Node::Nbt(NbtTag::List(items)) => {
                visit_items(NodeItems::Tags(items.into_iter()), visitor)
            }
            Node::Nbt(NbtTag::ByteArray(bytes)) => {
                visit_items(NodeItems::Bytes(bytes.into_vec().into_iter()), visitor)
            }
            Node::Nbt(NbtTag::IntArray(values)) => {
                visit_items(NodeItems::Ints(values.into_iter()), visitor)
            }
            Node::Nbt(NbtTag::LongArray(values)) => {
                visit_items(NodeItems::Longs(values.into_iter()), visitor)
            }
            Node::Json(Json::Map(entries)) => {
                visit_entries(NodeEntries::Json(entries.into_iter()), visitor)
            }
            Node::Nbt(NbtTag::Compound(compound)) => {
                visit_entries(NodeEntries::Tags(compound.child_tags.into_iter()), visitor)
            }
            Node::Nbt(tag) => match NumberTag::of(&tag) {
                Some(number) => Ok(number.deserialize_any(visitor)?),
                None => Err(ReadError::custom("null is not a value")),
            },
        }
    }

    integers! {
        deserialize_i8,
        deserialize_i16,
        deserialize_i32,
        deserialize_i64,
        deserialize_u8,
        deserialize_u16,
        deserialize_u32,
        deserialize_u64,
    }

    numbers! {
        deserialize_bool,
        deserialize_f32,
        deserialize_f64,
    }

    fn deserialize_bytes<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, ReadError> {
        match self.0 {
            Node::Nbt(tag) => Ok(TagDeserializer(tag).deserialize_bytes(visitor)?),
            json @ Node::Json(_) => Reader(json).deserialize_any(visitor),
        }
    }

    fn deserialize_byte_buf<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, ReadError> {
        self.deserialize_bytes(visitor)
    }

    fn deserialize_unit<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, ReadError> {
        match self.0 {
            Node::Nbt(NbtTag::End) => visitor.visit_unit(),
            node => Reader(node).deserialize_any(visitor),
        }
    }

    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, ReadError> {
        match self.0 {
            Node::Json(Json::Null) => Err(ReadError::custom("null is not a value")),
            Node::Nbt(NbtTag::End) => visitor.visit_none(),
            _ => visitor.visit_some(self),
        }
    }

    fn deserialize_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, ReadError> {
        if name == HELD {
            return visitor.visit_newtype_struct(self);
        }
        let format = self.0.format();
        match self.0.into_entries() {
            Ok(entries) => {
                Fields { format, entries }.read_struct(fields, Unread::Reported, visitor)
            }
            Err(other) => Reader(other).deserialize_any(visitor),
        }
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        visitor: V,
    ) -> Result<V::Value, ReadError> {
        match self.0 {
            Node::Nbt(tag) => match ArrayAccess::of(name, tag) {
                Ok(array) => Ok(visitor.visit_enum(array)?),
                Err(tag) => visitor.visit_newtype_struct(Reader(Node::Nbt(tag))),
            },
            json @ Node::Json(_) => visitor.visit_newtype_struct(Reader(json)),
        }
    }

    fn deserialize_enum<V: Visitor<'de>>(
        self,
        _name: &'static str,
        _variants: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, ReadError> {
        match self.0 {
            Node::Json(Json::String(name)) | Node::Nbt(NbtTag::String(name)) => {
                visitor.visit_enum(name.into_deserializer())
            }
            other => {
                let mut entries = match other.into_entries() {
                    Ok(entries) => entries.into_iter(),
                    Err(other) => return Reader(other).deserialize_any(visitor),
                };
                match (entries.next(), entries.next()) {
                    (Some((name, value)), None) => visitor.visit_enum(Chosen::entry(name, value)),
                    _ => Err(ReadError::custom(
                        "expected the name of a variant or a map of one entry",
                    )),
                }
            }
        }
    }

    fn deserialize_ignored_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, ReadError> {
        visitor.visit_unit()
    }

    fn is_human_readable(&self) -> bool {
        self.0.format() == Format::Json
    }

    forward_to_deserialize_any! {
        i128 u128 char str string unit_struct seq tuple tuple_struct map identifier
    }
}
