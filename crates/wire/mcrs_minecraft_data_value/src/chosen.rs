use std::borrow::Cow;

use mcrs_minecraft_resource::{ResourceLocation, ResourceLocationBuf, unknown_entry};
use serde::de::value::U64Deserializer;
use serde::de::{
    self, DeserializeSeed, EnumAccess, Error as _, Unexpected, VariantAccess, Visitor,
};
use serde::{Deserialize, Deserializer, forward_to_deserialize_any};

use crate::data_kind::DataKind;
use crate::data_value::DataValue;
use crate::data_value_ref::DataValueRef;
use crate::node::Node;
use crate::read_error::ReadError;
use crate::reader::{Key, Reader};

enum Variant {
    Name(Cow<'static, str>),
    Index(u64),
}

enum Body {
    Fields(Node),
    Value(Node),
}

pub(crate) struct Chosen {
    variant: Variant,
    body: Body,
}

impl Chosen {
    pub(crate) fn entry(name: String, value: Node) -> Self {
        Self {
            variant: Variant::Name(Cow::Owned(name)),
            body: Body::Value(value),
        }
    }

    fn into_reader(self) -> Reader {
        match self.body {
            Body::Fields(node) | Body::Value(node) => Reader(node),
        }
    }
}

fn take_name<E: de::Error>(value: &mut Node, key: &'static str) -> Result<String, E> {
    if DataValueRef::new(value).kind() != DataKind::Map {
        return Err(E::custom(format_args!(
            "expected a map with the key `{key}`"
        )));
    }
    let mut names = value
        .take_all(key)
        .into_iter()
        .filter(|name| !name.is_null());
    let name = names.next().ok_or_else(|| E::missing_field(key))?;
    if names.next().is_some() {
        return Err(E::duplicate_field(key));
    }
    String::deserialize(Reader(name)).map_err(|error| E::custom(error.at_key(key.to_owned())))
}

pub fn by_tag<'de, E: de::Error>(
    value: DataValue,
    tag: &'static str,
) -> Result<impl Deserializer<'de>, E> {
    let DataValue(mut fields) = value;
    let name = take_name(&mut fields, tag)?;
    Ok(Chosen {
        variant: Variant::Name(Cow::Owned(name)),
        body: Body::Fields(fields),
    })
}

#[must_use]
pub fn by_index<'de>(value: DataValueRef<'_>, index: u64) -> impl Deserializer<'de> {
    Chosen {
        variant: Variant::Index(index),
        body: Body::Value(value.to_node()),
    }
}

pub fn by_registry<'de, E: de::Error>(
    value: DataValue,
    key: &'static str,
    registry: ResourceLocation<'static>,
    variant: fn(&str) -> Option<&'static str>,
    is_known: fn(&str) -> bool,
) -> Result<impl Deserializer<'de>, E> {
    let DataValue(mut fields) = value;
    let name = take_name::<E>(&mut fields, key)?;
    let location = ResourceLocationBuf::read(&name).map_err(E::custom)?;
    if let Some(variant) = variant(location.as_str()) {
        return Ok(Chosen {
            variant: Variant::Name(Cow::Borrowed(variant)),
            body: Body::Fields(fields),
        });
    }
    Err(if is_known(location.as_str()) {
        E::custom(format_args!("{location} is not supported by {registry}"))
    } else {
        E::custom(unknown_entry(registry, &location))
    })
}

impl<'de> Deserializer<'de> for Chosen {
    type Error = ReadError;

    fn deserialize_any<V: Visitor<'de>>(self, _visitor: V) -> Result<V::Value, ReadError> {
        Err(ReadError::custom("a chosen variant is read as an enum"))
    }

    fn deserialize_enum<V: Visitor<'de>>(
        self,
        _name: &'static str,
        _variants: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, ReadError> {
        visitor.visit_enum(self)
    }

    forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string bytes byte_buf
        option unit unit_struct newtype_struct seq tuple tuple_struct map struct identifier
        ignored_any
    }
}

impl<'de> EnumAccess<'de> for Chosen {
    type Error = ReadError;
    type Variant = Self;

    fn variant_seed<V: DeserializeSeed<'de>>(self, seed: V) -> Result<(V::Value, Self), ReadError> {
        let variant = match &self.variant {
            Variant::Name(name) => seed.deserialize(Key(name))?,
            Variant::Index(index) => seed.deserialize(U64Deserializer::<ReadError>::new(*index))?,
        };
        Ok((variant, self))
    }
}

impl<'de> VariantAccess<'de> for Chosen {
    type Error = ReadError;

    fn unit_variant(self) -> Result<(), ReadError> {
        match self.body {
            Body::Fields(_) => Ok(()),
            Body::Value(_) => Err(ReadError::invalid_type(
                Unexpected::NewtypeVariant,
                &"unit variant",
            )),
        }
    }

    fn newtype_variant_seed<T: DeserializeSeed<'de>>(self, seed: T) -> Result<T::Value, ReadError> {
        seed.deserialize(self.into_reader())
    }

    fn tuple_variant<V: Visitor<'de>>(self, len: usize, visitor: V) -> Result<V::Value, ReadError> {
        self.into_reader().deserialize_tuple(len, visitor)
    }

    fn struct_variant<V: Visitor<'de>>(
        self,
        fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, ReadError> {
        self.into_reader().deserialize_struct("", fields, visitor)
    }
}
