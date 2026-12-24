use std::fmt;

use serde::de::{Error as _, MapAccess, Visitor};
use serde::{Deserializer, forward_to_deserialize_any};

use crate::fields::HELD;
use crate::node::{Format, Node};
use crate::reader::Reader;

pub struct HeldStruct<D>(pub D);

impl<'de, D: Deserializer<'de>> Deserializer<'de> for HeldStruct<D> {
    type Error = D::Error;

    fn deserialize_any<V: Visitor<'de>>(self, _visitor: V) -> Result<V::Value, D::Error> {
        Err(D::Error::custom("a held struct is read by its fields"))
    }

    fn deserialize_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, D::Error> {
        let format = Format::of(&self.0);
        self.0.deserialize_struct(
            HELD,
            fields,
            Hold {
                name,
                fields,
                format,
                visitor,
            },
        )
    }

    forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string bytes byte_buf
        option unit unit_struct newtype_struct seq tuple tuple_struct map enum identifier
        ignored_any
    }
}

struct Hold<V> {
    name: &'static str,
    fields: &'static [&'static str],
    format: Format,
    visitor: V,
}

impl<'de, V: Visitor<'de>> Visitor<'de> for Hold<V> {
    type Value = V::Value;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        self.visitor.expecting(f)
    }

    fn visit_newtype_struct<D: Deserializer<'de>>(self, held: D) -> Result<V::Value, D::Error> {
        held.deserialize_struct(self.name, self.fields, self.visitor)
    }

    fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<V::Value, A::Error> {
        Reader(Node::hold_map(map, self.format)?)
            .deserialize_struct(self.name, self.fields, self.visitor)
            .map_err(A::Error::custom)
    }
}
