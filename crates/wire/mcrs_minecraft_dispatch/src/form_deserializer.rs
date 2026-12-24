use serde::de::value::MapAccessDeserializer;
use serde::de::{MapAccess, SeqAccess, Visitor};
use serde::{Deserializer, forward_to_deserialize_any};

pub struct MapFormDeserializer<A> {
    map: A,
    human_readable: bool,
}

impl<A> MapFormDeserializer<A> {
    pub fn new(map: A, human_readable: bool) -> Self {
        Self {
            map,
            human_readable,
        }
    }
}

impl<'de, A: MapAccess<'de>> Deserializer<'de> for MapFormDeserializer<A> {
    type Error = A::Error;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, A::Error> {
        visitor.visit_map(self.map)
    }

    fn deserialize_enum<V: Visitor<'de>>(
        self,
        name: &'static str,
        variants: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, A::Error> {
        MapAccessDeserializer::new(self.map).deserialize_enum(name, variants, visitor)
    }

    fn is_human_readable(&self) -> bool {
        self.human_readable
    }

    forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string bytes byte_buf
        option unit unit_struct newtype_struct seq tuple tuple_struct map struct identifier
        ignored_any
    }
}

pub struct SeqFormDeserializer<A> {
    seq: A,
    human_readable: bool,
}

impl<A> SeqFormDeserializer<A> {
    pub fn new(seq: A, human_readable: bool) -> Self {
        Self {
            seq,
            human_readable,
        }
    }
}

impl<'de, A: SeqAccess<'de>> Deserializer<'de> for SeqFormDeserializer<A> {
    type Error = A::Error;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, A::Error> {
        visitor.visit_seq(self.seq)
    }

    fn is_human_readable(&self) -> bool {
        self.human_readable
    }

    forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string bytes byte_buf
        option unit unit_struct newtype_struct seq tuple tuple_struct map struct enum identifier
        ignored_any
    }
}
