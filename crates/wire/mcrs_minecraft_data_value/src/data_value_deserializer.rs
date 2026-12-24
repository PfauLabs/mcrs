use std::marker::PhantomData;

use serde::Deserializer;
use serde::de::{self, Visitor};

use crate::reader::Reader;

pub(crate) struct DataValueDeserializer<E> {
    reader: Reader,
    error: PhantomData<fn() -> E>,
}

impl<E> DataValueDeserializer<E> {
    pub(crate) fn new(reader: Reader) -> Self {
        Self {
            reader,
            error: PhantomData,
        }
    }
}

macro_rules! read_with {
    ($($method:ident($($name:ident: $ty:ty),*)),* $(,)?) => {$(
        fn $method<V: Visitor<'de>>(self, $($name: $ty,)* visitor: V) -> Result<V::Value, E> {
            self.reader.$method($($name,)* visitor).map_err(E::custom)
        }
    )*};
}

impl<'de, E: de::Error> Deserializer<'de> for DataValueDeserializer<E> {
    type Error = E;

    read_with! {
        deserialize_any(),
        deserialize_bool(),
        deserialize_i8(),
        deserialize_i16(),
        deserialize_i32(),
        deserialize_i64(),
        deserialize_i128(),
        deserialize_u8(),
        deserialize_u16(),
        deserialize_u32(),
        deserialize_u64(),
        deserialize_u128(),
        deserialize_f32(),
        deserialize_f64(),
        deserialize_char(),
        deserialize_str(),
        deserialize_string(),
        deserialize_bytes(),
        deserialize_byte_buf(),
        deserialize_option(),
        deserialize_unit(),
        deserialize_unit_struct(name: &'static str),
        deserialize_newtype_struct(name: &'static str),
        deserialize_seq(),
        deserialize_tuple(len: usize),
        deserialize_tuple_struct(name: &'static str, len: usize),
        deserialize_map(),
        deserialize_struct(name: &'static str, fields: &'static [&'static str]),
        deserialize_enum(name: &'static str, variants: &'static [&'static str]),
        deserialize_identifier(),
        deserialize_ignored_any(),
    }

    fn is_human_readable(&self) -> bool {
        self.reader.is_human_readable()
    }
}
