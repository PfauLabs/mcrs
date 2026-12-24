use std::mem;

use serde::de::{Error as _, Visitor};
use serde::{Deserializer, forward_to_deserialize_any};

use crate::chosen::Chosen;
use crate::fields::{Fields, HELD, Unread};
use crate::node::{Format, NodeEntries};
use crate::read_error::ReadError;
use crate::reader::visit_entries;

pub(crate) struct Rest<'a>(pub(crate) &'a mut Fields);

impl<'de> Deserializer<'de> for Rest<'_> {
    type Error = ReadError;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, ReadError> {
        visit_entries(
            NodeEntries::Nodes(mem::take(&mut self.0.entries).into_iter()),
            visitor,
        )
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
        self.0.read_struct(fields, Unread::Kept, visitor)
    }

    fn deserialize_enum<V: Visitor<'de>>(
        self,
        _name: &'static str,
        variants: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, ReadError> {
        let entry = self
            .0
            .entries
            .extract_if(.., |(key, _)| variants.contains(&key.as_str()))
            .next();
        let (name, value) =
            entry.ok_or_else(|| ReadError::custom("no key of a flattened enum is present"))?;
        visitor.visit_enum(Chosen::entry(name, value))
    }

    fn deserialize_option<V: Visitor<'de>>(self, _visitor: V) -> Result<V::Value, ReadError> {
        Err(ReadError::custom("a flattened field cannot be optional"))
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        _name: &'static str,
        visitor: V,
    ) -> Result<V::Value, ReadError> {
        visitor.visit_newtype_struct(self)
    }

    fn is_human_readable(&self) -> bool {
        self.0.format == Format::Json
    }

    forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string bytes byte_buf
        unit unit_struct seq tuple tuple_struct map identifier ignored_any
    }
}
