use std::borrow::Cow;

use serde::de::value::{MapAccessDeserializer, MapDeserializer, SeqDeserializer};
use serde::de::{self, DeserializeSeed, IntoDeserializer, Visitor};
use serde::{Deserialize, forward_to_deserialize_any};

use mcrs_minecraft_nbt::{
    CompoundRef, Error, Kind, NBT_ARRAY_TAG, NBT_BYTE_ARRAY_TAG, NBT_INT_ARRAY_TAG,
    NBT_LONG_ARRAY_TAG, NbtTag, TagRef, TextRef,
};

use crate::number::NumberDeserializer;

pub type Result<T> = std::result::Result<T, Error>;

pub fn from_tag<'de, T: Deserialize<'de>>(tag: NbtTag) -> Result<T> {
    T::deserialize(TagDeserializer(tag))
}

pub fn from_compound<'de, T: Deserialize<'de>>(compound: impl Into<CompoundRef<'de>>) -> Result<T> {
    T::deserialize(TagDeserializer(compound.into()))
}

pub fn from_tag_ref<'de, T: Deserialize<'de>>(tag: impl Into<TagRef<'de>>) -> Result<T> {
    T::deserialize(TagDeserializer(tag.into()))
}

#[derive(Debug)]
pub struct TagDeserializer<T = NbtTag>(pub T);

impl<'de, T> IntoDeserializer<'de, Error> for TagDeserializer<T>
where
    Self: de::Deserializer<'de, Error = Error>,
{
    type Deserializer = Self;

    fn into_deserializer(self) -> Self {
        self
    }
}

macro_rules! number_read {
    ($($name:ident),* $(,)?) => {$(
        fn $name<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
            match self.0.as_number() {
                Some(number) => NumberDeserializer::new(number).$name(visitor),
                None => self.deserialize_any(visitor),
            }
        }
    )*};
}

fn end_is_no_value() -> Error {
    Error::SerdeError("cannot deserialize a value from TAG_End".to_string())
}

impl<'de> de::Deserializer<'de> for TagDeserializer {
    type Error = Error;

    forward_to_deserialize_any! {
        char str string seq tuple tuple_struct map struct identifier
    }

    fn deserialize_unit_struct<V: Visitor<'de>>(
        self,
        _name: &'static str,
        visitor: V,
    ) -> Result<V::Value> {
        self.deserialize_unit(visitor)
    }

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        match self.0 {
            NbtTag::String(v) => visitor.visit_string(v.into()),
            NbtTag::ByteArray(v) => visitor.visit_seq(SeqDeserializer::new(
                v.into_vec()
                    .into_iter()
                    .map(|b| TagDeserializer(NbtTag::Byte(b as i8))),
            )),
            NbtTag::IntArray(v) => visitor.visit_seq(SeqDeserializer::new(
                v.iter().map(|v| TagDeserializer(NbtTag::Int(v))),
            )),
            NbtTag::LongArray(v) => visitor.visit_seq(SeqDeserializer::new(
                v.iter().map(|v| TagDeserializer(NbtTag::Long(v))),
            )),
            NbtTag::List(v) => {
                visitor.visit_seq(SeqDeserializer::new(v.into_iter().map(TagDeserializer)))
            }
            NbtTag::Compound(v) => visitor.visit_map(MapDeserializer::new(
                v.into_iter()
                    .map(|(key, tag)| (String::from(key), TagDeserializer(tag))),
            )),
            other => NumberDeserializer::new(other.as_number().ok_or_else(end_is_no_value)?)
                .deserialize_any(visitor),
        }
    }

    number_read!(
        deserialize_bool,
        deserialize_i8,
        deserialize_i16,
        deserialize_i32,
        deserialize_i64,
        deserialize_f32,
        deserialize_f64,
        deserialize_u8,
        deserialize_u16,
        deserialize_u32,
        deserialize_u64,
    );

    fn deserialize_bytes<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        match self.0 {
            NbtTag::ByteArray(v) => visitor.visit_bytes(&v),
            NbtTag::IntArray(v) => {
                visitor.visit_byte_buf(v.iter().flat_map(i32::to_be_bytes).collect())
            }
            NbtTag::LongArray(v) => {
                visitor.visit_byte_buf(v.iter().flat_map(i64::to_be_bytes).collect())
            }
            other => TagDeserializer(other).deserialize_any(visitor),
        }
    }

    fn deserialize_byte_buf<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        self.deserialize_bytes(visitor)
    }

    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        match self.0 {
            NbtTag::End => visitor.visit_none(),
            other => visitor.visit_some(TagDeserializer(other)),
        }
    }

    fn deserialize_unit<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        match self.0 {
            NbtTag::End => visitor.visit_unit(),
            other => TagDeserializer(other).deserialize_any(visitor),
        }
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        visitor: V,
    ) -> Result<V::Value> {
        match array_name(name, self.0.kind()) {
            Some(variant) => visitor.visit_enum(ArrayAccess {
                tag: self.0,
                variant,
            }),
            None => visitor.visit_newtype_struct(self),
        }
    }

    fn deserialize_enum<V: Visitor<'de>>(
        self,
        _name: &'static str,
        _variants: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value> {
        match self.0 {
            NbtTag::String(variant) => {
                visitor.visit_enum(String::from(variant).into_deserializer())
            }
            NbtTag::Compound(v) if v.len() == 1 => {
                visitor.visit_enum(MapAccessDeserializer::new(MapDeserializer::new(
                    v.into_iter()
                        .map(|(key, tag)| (String::from(key), TagDeserializer(tag))),
                )))
            }
            other => TagDeserializer(other).deserialize_any(visitor),
        }
    }

    fn deserialize_ignored_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        visitor.visit_unit()
    }

    fn is_human_readable(&self) -> bool {
        false
    }
}

impl<'de> de::Deserializer<'de> for TagDeserializer<CompoundRef<'de>> {
    type Error = Error;

    forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string bytes byte_buf unit
        unit_struct seq tuple tuple_struct map struct enum identifier ignored_any
    }

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        visitor.visit_map(MapDeserializer::new(
            self.0
                .iter()
                .map(|(key, tag)| (key.as_str(), TagDeserializer(tag))),
        ))
    }

    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        visitor.visit_some(self)
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        _name: &'static str,
        visitor: V,
    ) -> Result<V::Value> {
        visitor.visit_newtype_struct(self)
    }

    fn is_human_readable(&self) -> bool {
        false
    }
}

impl<'de> de::Deserializer<'de> for TagDeserializer<TagRef<'de>> {
    type Error = Error;

    forward_to_deserialize_any! {
        char str string seq tuple tuple_struct map struct identifier
    }

    fn deserialize_unit_struct<V: Visitor<'de>>(
        self,
        _name: &'static str,
        visitor: V,
    ) -> Result<V::Value> {
        self.deserialize_unit(visitor)
    }

    number_read!(
        deserialize_bool,
        deserialize_i8,
        deserialize_i16,
        deserialize_i32,
        deserialize_i64,
        deserialize_f32,
        deserialize_f64,
        deserialize_u8,
        deserialize_u16,
        deserialize_u32,
        deserialize_u64,
    );

    fn deserialize_unit<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        match self.0 {
            TagRef::End => visitor.visit_unit(),
            _ => self.deserialize_any(visitor),
        }
    }

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        match self.0 {
            TagRef::String(v) => visit_text(v, visitor),
            TagRef::ByteArray(v) => visitor.visit_seq(SeqDeserializer::new(
                v.iter().map(|&b| TagDeserializer(TagRef::Byte(b as i8))),
            )),
            TagRef::IntArray(v) => visitor.visit_seq(SeqDeserializer::new(
                v.iter().map(|v| TagDeserializer(TagRef::Int(v))),
            )),
            TagRef::LongArray(v) => visitor.visit_seq(SeqDeserializer::new(
                v.iter().map(|v| TagDeserializer(TagRef::Long(v))),
            )),
            TagRef::List(v) => {
                visitor.visit_seq(SeqDeserializer::new(v.iter().map(TagDeserializer)))
            }
            TagRef::Compound(v) => TagDeserializer(v).deserialize_any(visitor),
            other => NumberDeserializer::new(other.as_number().ok_or_else(end_is_no_value)?)
                .deserialize_any(visitor),
        }
    }

    fn deserialize_bytes<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        match self.0 {
            TagRef::ByteArray(v) => visitor.visit_borrowed_bytes(v),
            TagRef::IntArray(v) => visitor.visit_byte_buf(v.as_chunks().as_flattened().to_vec()),
            TagRef::LongArray(v) => visitor.visit_byte_buf(v.as_chunks().as_flattened().to_vec()),
            _ => self.deserialize_any(visitor),
        }
    }

    fn deserialize_byte_buf<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        self.deserialize_bytes(visitor)
    }

    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        match self.0 {
            TagRef::End => visitor.visit_none(),
            _ => visitor.visit_some(self),
        }
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        visitor: V,
    ) -> Result<V::Value> {
        match array_name(name, self.0.kind()) {
            Some(variant) => visitor.visit_enum(ArrayAccess {
                tag: self.0,
                variant,
            }),
            None => visitor.visit_newtype_struct(self),
        }
    }

    fn deserialize_enum<V: Visitor<'de>>(
        self,
        _name: &'static str,
        _variants: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value> {
        match self.0 {
            TagRef::String(variant) => visitor.visit_enum(variant.as_str().into_deserializer()),
            TagRef::Compound(v) if v.len() == 1 => {
                visitor.visit_enum(MapAccessDeserializer::new(MapDeserializer::new(
                    v.iter()
                        .map(|(key, tag)| (key.as_str(), TagDeserializer(tag))),
                )))
            }
            _ => self.deserialize_any(visitor),
        }
    }

    fn deserialize_ignored_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        visitor.visit_unit()
    }

    fn is_human_readable(&self) -> bool {
        false
    }
}

fn visit_text<'de, V: Visitor<'de>>(text: TextRef<'de>, visitor: V) -> Result<V::Value> {
    match text.as_str() {
        Cow::Borrowed(text) => visitor.visit_borrowed_str(text),
        Cow::Owned(text) => visitor.visit_string(text),
    }
}

fn array_name(name: &str, kind: Option<Kind>) -> Option<&'static str> {
    let variant = match kind? {
        Kind::ByteArray => NBT_BYTE_ARRAY_TAG,
        Kind::IntArray => NBT_INT_ARRAY_TAG,
        Kind::LongArray => NBT_LONG_ARRAY_TAG,
        _ => return None,
    };
    (name == NBT_ARRAY_TAG).then_some(variant)
}

struct ArrayAccess<T> {
    tag: T,
    variant: &'static str,
}

impl<'de, T> de::EnumAccess<'de> for ArrayAccess<T>
where
    TagDeserializer<T>: de::Deserializer<'de, Error = Error>,
{
    type Error = Error;
    type Variant = Self;

    fn variant_seed<V: DeserializeSeed<'de>>(self, seed: V) -> Result<(V::Value, Self)> {
        let variant = seed.deserialize(self.variant.into_deserializer())?;
        Ok((variant, self))
    }
}

impl<'de, T> de::VariantAccess<'de> for ArrayAccess<T>
where
    TagDeserializer<T>: de::Deserializer<'de, Error = Error>,
{
    type Error = Error;

    fn unit_variant(self) -> Result<()> {
        Err(Error::UnsupportedType("array as unit variant".to_string()))
    }

    fn newtype_variant_seed<S: DeserializeSeed<'de>>(self, seed: S) -> Result<S::Value> {
        seed.deserialize(TagDeserializer(self.tag))
    }

    fn tuple_variant<V: Visitor<'de>>(self, _len: usize, _visitor: V) -> Result<V::Value> {
        Err(Error::UnsupportedType("array as tuple variant".to_string()))
    }

    fn struct_variant<V: Visitor<'de>>(
        self,
        _fields: &'static [&'static str],
        _visitor: V,
    ) -> Result<V::Value> {
        Err(Error::UnsupportedType(
            "array as struct variant".to_string(),
        ))
    }
}
