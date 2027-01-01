use mcrs_minecraft_nbt::{
    NBT_ARRAY_TAG, NBT_BYTE_ARRAY_TAG, NBT_COMPOUND_TAG, NBT_INT_ARRAY_TAG, NBT_LONG_ARRAY_TAG,
    TagRef,
};
use mcrs_minecraft_nbt_serde::whole;
use serde::de::{DeserializeSeed, Error as _, IntoDeserializer, SeqAccess, Unexpected, Visitor};
use serde::{Deserializer, forward_to_deserialize_any};

use crate::chosen::{Chosen, tag_name};
use crate::data_kind::DataKind;
use crate::data_value_ref::DataValueRef;
use crate::fields::{Fields, HELD, Nulls, Unread, has_flattened, visit_entries};
use crate::json::Json;
use crate::node::Format;
use crate::read_error::ReadError;
use crate::source::{Hidden, Source};

pub(crate) struct Reader<'a>(pub(crate) DataValueRef<'a>);

struct ItemAccess<I> {
    items: I,
    index: usize,
}

impl<'de, 'a, I: ExactSizeIterator<Item = Source<'a>>> SeqAccess<'de> for ItemAccess<I> {
    type Error = ReadError;

    fn next_element_seed<T: DeserializeSeed<'de>>(
        &mut self,
        seed: T,
    ) -> Result<Option<T::Value>, ReadError> {
        let Some(item) = self.items.next() else {
            return Ok(None);
        };
        let index = self.index;
        self.index = index.saturating_add(1);
        seed.deserialize(Reader(DataValueRef::of(item)))
            .map(Some)
            .map_err(|error| error.at_index(index))
    }

    fn size_hint(&self) -> Option<usize> {
        Some(self.items.len())
    }
}

fn visit_items<'de, 'a, V: Visitor<'de>>(
    items: impl ExactSizeIterator<Item = Source<'a>>,
    visitor: V,
) -> Result<V::Value, ReadError> {
    let length = items.len();
    let mut access = ItemAccess { items, index: 0 };
    let value = visitor.visit_seq(&mut access)?;
    match access.items.len() {
        0 => Ok(value),
        _ => Err(ReadError::invalid_length(
            length,
            &"fewer elements in sequence",
        )),
    }
}

struct Reads<'a> {
    kind: Option<u8>,
    value: DataValueRef<'a>,
}

impl<'de> SeqAccess<'de> for Reads<'_> {
    type Error = ReadError;

    fn next_element_seed<T: DeserializeSeed<'de>>(
        &mut self,
        seed: T,
    ) -> Result<Option<T::Value>, ReadError> {
        match self.kind.take() {
            Some(kind) => seed.deserialize(kind.into_deserializer()),
            None => seed.deserialize(Reader(self.value)),
        }
        .map(Some)
    }
}

pub(crate) const TAGGED: &str = "(tag) ";
const STATED: &str = "(stated) ";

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
            match (self.0.source, self.0.number()) {
                (Source::Json(&Json::Float(value)), _) => match whole(value) {
                    Some(value) => visitor.visit_i64(value),
                    None => visitor.visit_f64(value),
                },
                (_, Some(number)) => Ok(number.$method(visitor)?),
                (_, None) => self.deserialize_any(visitor),
            }
        }
    )*};
}

impl<'de> Deserializer<'de> for Reader<'_> {
    type Error = ReadError;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, ReadError> {
        if let Some(items) = self.0.item_iter() {
            return visit_items(items, visitor);
        }
        if let Some(entries) = self.0.entry_iter() {
            return visit_entries(entries, Nulls::Read, visitor);
        }
        match self.0.source {
            Source::Json(Json::Null) => visitor.visit_unit(),
            Source::Json(&Json::Bool(value)) => visitor.visit_bool(value),
            Source::Json(&Json::Signed(value)) => visitor.visit_i64(value),
            Source::Json(&Json::Unsigned(value)) => visitor.visit_u64(value),
            Source::Json(&Json::Float(value)) => visitor.visit_f64(value),
            Source::Json(Json::String(value)) => visitor.visit_str(value),
            Source::Nbt(TagRef::String(value)) => visitor.visit_str(&value.as_str()),
            _ => match self.0.number() {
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
        match self.0.source {
            Source::Nbt(TagRef::ByteArray(bytes)) => visitor.visit_bytes(bytes),
            Source::Nbt(TagRef::IntArray(values)) => {
                visitor.visit_bytes(values.as_chunks().as_flattened())
            }
            Source::Nbt(TagRef::LongArray(values)) => {
                visitor.visit_bytes(values.as_chunks().as_flattened())
            }
            _ => self.deserialize_any(visitor),
        }
    }

    fn deserialize_byte_buf<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, ReadError> {
        self.deserialize_bytes(visitor)
    }

    fn deserialize_unit<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, ReadError> {
        self.deserialize_any(visitor)
    }

    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, ReadError> {
        match self.0.source {
            Source::Json(Json::Null) => Err(ReadError::custom("null is not a value")),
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
        if self.0.kind() == DataKind::List {
            return Err(ReadError::invalid_type(Unexpected::Seq, &visitor));
        }
        let Some(entries) = self.0.entry_iter() else {
            return self.deserialize_any(visitor);
        };
        if name.starts_with(STATED) {
            return visit_entries(entries, Nulls::Read, visitor);
        }
        if !has_flattened(fields) {
            return visit_entries(entries, Nulls::Dropped, visitor);
        }
        Fields {
            format: self.0.format(),
            entries: entries.collect(),
        }
        .read_struct(fields, Unread::Reported, visitor)
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        visitor: V,
    ) -> Result<V::Value, ReadError> {
        if name == HELD {
            return visitor.visit_some(self);
        }
        if name == NBT_COMPOUND_TAG
            && self.0.hidden.is_none()
            && let Source::Nbt(held @ TagRef::Compound(_)) = self.0.source
            && let Some(encoded) = held.encoded()
        {
            return visitor.visit_bytes(encoded.payload());
        }
        let array = match self.0.source {
            Source::Nbt(TagRef::ByteArray(_)) => NBT_BYTE_ARRAY_TAG,
            Source::Nbt(TagRef::IntArray(_)) => NBT_INT_ARRAY_TAG,
            Source::Nbt(TagRef::LongArray(_)) => NBT_LONG_ARRAY_TAG,
            _ => return visitor.visit_newtype_struct(self),
        };
        if name == NBT_ARRAY_TAG {
            return visitor.visit_enum(Chosen::entry(array.into(), self.0));
        }
        visitor.visit_newtype_struct(self)
    }

    fn deserialize_tuple_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        _len: usize,
        visitor: V,
    ) -> Result<V::Value, ReadError> {
        if name == HELD {
            return visitor.visit_seq(Reads {
                kind: Some(self.0.kind().code()),
                value: self.0,
            });
        }
        self.deserialize_any(visitor)
    }

    fn deserialize_enum<V: Visitor<'de>>(
        self,
        name: &'static str,
        _variants: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, ReadError> {
        if let Some(key) = name.strip_prefix(TAGGED) {
            let name = tag_name(self.0, key)?;
            let hidden = Hidden {
                key,
                outer: self.0.hidden,
            };
            let fields = DataValueRef {
                source: self.0.source,
                hidden: Some(&hidden),
            };
            return visitor.visit_enum(Chosen::fields(name, fields));
        }
        if let Some(name) = self.0.as_str() {
            return visitor.visit_enum(name.as_ref().into_deserializer());
        }
        let Some(mut entries) = self.0.entry_iter() else {
            return self.deserialize_any(visitor);
        };
        match (entries.next(), entries.next()) {
            (Some((name, value)), None) => {
                visitor.visit_enum(Chosen::entry(name, DataValueRef::of(value)))
            }
            _ => Err(ReadError::custom(
                "expected the name of a variant or a map of one entry",
            )),
        }
    }

    fn deserialize_ignored_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, ReadError> {
        visitor.visit_unit()
    }

    fn is_human_readable(&self) -> bool {
        self.0.format() == Format::Json
    }

    forward_to_deserialize_any! {
        i128 u128 char str string unit_struct seq tuple map identifier
    }
}
