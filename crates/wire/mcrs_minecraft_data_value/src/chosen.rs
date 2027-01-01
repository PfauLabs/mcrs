use std::borrow::Cow;

use serde::Deserialize;
use serde::de::{DeserializeSeed, EnumAccess, Error as _, Unexpected, VariantAccess, Visitor};
use serde::{Deserializer, de};

use crate::data_kind::DataKind;
use crate::data_value_ref::DataValueRef;
use crate::read_error::ReadError;
use crate::reader::{Key, Reader};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Body {
    Fields,
    Value,
}

pub(crate) struct Chosen<'a> {
    name: Cow<'a, str>,
    value: DataValueRef<'a>,
    body: Body,
}

impl<'a> Chosen<'a> {
    pub(crate) fn entry(name: Cow<'a, str>, value: DataValueRef<'a>) -> Self {
        Self {
            name,
            value,
            body: Body::Value,
        }
    }

    pub(crate) fn fields(name: Cow<'a, str>, value: DataValueRef<'a>) -> Self {
        Self {
            name,
            value,
            body: Body::Fields,
        }
    }
}

pub(crate) fn tag_name<'a>(
    value: DataValueRef<'a>,
    key: &'static str,
) -> Result<Cow<'a, str>, ReadError> {
    if value.kind() != DataKind::Map {
        return Err(ReadError::custom(format_args!(
            "expected a map with the key `{key}`"
        )));
    }
    let name = value
        .get(key)
        .ok_or_else(|| <ReadError as de::Error>::missing_field(key))?;
    match name.as_str() {
        Some(name) => Ok(name),
        None => Err(match String::deserialize(Reader(name)) {
            Ok(name) => ReadError::custom(format_args!("`{name}` is not a text")),
            Err(error) => error.at_key(key),
        }),
    }
}

impl<'de> EnumAccess<'de> for Chosen<'_> {
    type Error = ReadError;
    type Variant = Self;

    fn variant_seed<V: DeserializeSeed<'de>>(self, seed: V) -> Result<(V::Value, Self), ReadError> {
        Ok((seed.deserialize(Key(&self.name))?, self))
    }
}

impl<'de> VariantAccess<'de> for Chosen<'_> {
    type Error = ReadError;

    fn unit_variant(self) -> Result<(), ReadError> {
        match self.body {
            Body::Fields => Ok(()),
            Body::Value => Err(ReadError::invalid_type(
                Unexpected::NewtypeVariant,
                &"unit variant",
            )),
        }
    }

    fn newtype_variant_seed<T: DeserializeSeed<'de>>(self, seed: T) -> Result<T::Value, ReadError> {
        seed.deserialize(Reader(self.value))
    }

    fn tuple_variant<V: Visitor<'de>>(self, len: usize, visitor: V) -> Result<V::Value, ReadError> {
        Reader(self.value).deserialize_tuple(len, visitor)
    }

    fn struct_variant<V: Visitor<'de>>(
        self,
        fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, ReadError> {
        Reader(self.value).deserialize_struct("", fields, visitor)
    }
}
