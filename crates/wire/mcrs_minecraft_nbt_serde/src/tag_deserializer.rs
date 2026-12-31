use std::borrow::Borrow;

use serde::de::value::{MapAccessDeserializer, MapDeserializer, SeqDeserializer};
use serde::de::{self, DeserializeSeed, IntoDeserializer, Visitor};
use serde::{Deserialize, forward_to_deserialize_any};

use crate::whole::whole;

use mcrs_minecraft_nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_nbt::{
    Error, NBT_ARRAY_TAG, NBT_BYTE_ARRAY_TAG, NBT_INT_ARRAY_TAG, NBT_LONG_ARRAY_TAG, Number,
};

pub type Result<T> = std::result::Result<T, Error>;

pub fn from_tag<'de, T: Deserialize<'de>>(tag: NbtTag) -> Result<T> {
    T::deserialize(TagDeserializer(tag))
}

pub fn from_compound<'de, T: Deserialize<'de>>(compound: &'de NbtCompound) -> Result<T> {
    T::deserialize(TagDeserializer(compound))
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
                Some(number) => TagDeserializer(number).$name(visitor),
                None => self.deserialize_any(visitor),
            }
        }
    )*};
}

fn integer(number: Number) -> Option<i64> {
    match number {
        Number::Byte(v) => Some(v.into()),
        Number::Short(v) => Some(v.into()),
        Number::Int(v) => Some(v.into()),
        Number::Long(v) => Some(v),
        Number::Float(v) => whole(f64::from(v).trunc()),
        Number::Double(v) => whole(v.trunc()),
    }
}

macro_rules! numeric_read {
    ($name:ident, $visit:ident, $target:ty) => {
        fn $name<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
            match self.0 {
                Number::Byte(v) => visitor.$visit(v as $target),
                Number::Short(v) => visitor.$visit(v as $target),
                Number::Int(v) => visitor.$visit(v as $target),
                Number::Long(v) => visitor.$visit(v as $target),
                Number::Float(v) => visitor.$visit(v as $target),
                Number::Double(v) => visitor.$visit(v as $target),
            }
        }
    };
}

macro_rules! signed_read {
    ($name:ident) => {
        fn $name<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
            match integer(self.0) {
                Some(value) => visitor.visit_i64(value),
                None => self.deserialize_any(visitor),
            }
        }
    };
}

macro_rules! unsigned_read {
    ($name:ident, $tag:ident, $visit:ident, $target:ty) => {
        fn $name<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
            match self.0 {
                Number::$tag(v) => visitor.$visit(v as $target),
                _ => self.deserialize_i64(visitor),
            }
        }
    };
}

impl<'de> de::Deserializer<'de> for TagDeserializer<Number> {
    type Error = Error;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        match self.0 {
            Number::Byte(v) => visitor.visit_i8(v),
            Number::Short(v) => visitor.visit_i16(v),
            Number::Int(v) => visitor.visit_i32(v),
            Number::Long(v) => visitor.visit_i64(v),
            Number::Float(v) => visitor.visit_f32(v),
            Number::Double(v) => visitor.visit_f64(v),
        }
    }

    fn deserialize_bool<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        visitor.visit_bool(match self.0 {
            Number::Byte(v) => v != 0,
            Number::Short(v) => v != 0,
            Number::Int(v) => v != 0,
            Number::Long(v) => v != 0,
            Number::Float(v) => v != 0.0,
            Number::Double(v) => v != 0.0,
        })
    }

    signed_read!(deserialize_i8);
    signed_read!(deserialize_i16);
    signed_read!(deserialize_i32);
    signed_read!(deserialize_i64);
    numeric_read!(deserialize_f32, visit_f32, f32);
    numeric_read!(deserialize_f64, visit_f64, f64);
    unsigned_read!(deserialize_u8, Byte, visit_u8, u8);
    unsigned_read!(deserialize_u16, Short, visit_u16, u16);
    unsigned_read!(deserialize_u32, Int, visit_u32, u32);
    unsigned_read!(deserialize_u64, Long, visit_u64, u64);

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

    forward_to_deserialize_any! {
        i128 u128 char str string bytes byte_buf unit unit_struct seq tuple
        tuple_struct map struct enum identifier ignored_any
    }

    fn is_human_readable(&self) -> bool {
        false
    }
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
            NbtTag::String(v) => visitor.visit_string(v),
            NbtTag::ByteArray(v) => visitor.visit_seq(SeqDeserializer::new(
                v.into_vec()
                    .into_iter()
                    .map(|b| TagDeserializer(NbtTag::Byte(b as i8))),
            )),
            NbtTag::IntArray(v) => visitor.visit_seq(SeqDeserializer::new(
                v.into_iter().map(|v| TagDeserializer(NbtTag::Int(v))),
            )),
            NbtTag::LongArray(v) => visitor.visit_seq(SeqDeserializer::new(
                v.into_iter().map(|v| TagDeserializer(NbtTag::Long(v))),
            )),
            NbtTag::List(v) => {
                visitor.visit_seq(SeqDeserializer::new(v.into_iter().map(TagDeserializer)))
            }
            NbtTag::Compound(v) => visitor.visit_map(MapDeserializer::new(
                v.child_tags
                    .into_iter()
                    .map(|(key, tag)| (key, TagDeserializer(tag))),
            )),
            other => TagDeserializer(other.as_number().ok_or_else(end_is_no_value)?)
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
                visitor.visit_byte_buf(v.into_iter().flat_map(i32::to_be_bytes).collect())
            }
            NbtTag::LongArray(v) => {
                visitor.visit_byte_buf(v.into_iter().flat_map(i64::to_be_bytes).collect())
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
        match ArrayAccess::of(name, self.0) {
            Ok(array) => visitor.visit_enum(array),
            Err(tag) => visitor.visit_newtype_struct(TagDeserializer(tag)),
        }
    }

    fn deserialize_enum<V: Visitor<'de>>(
        self,
        _name: &'static str,
        _variants: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value> {
        match self.0 {
            NbtTag::String(variant) => visitor.visit_enum(variant.into_deserializer()),
            NbtTag::Compound(v) if v.child_tags.len() == 1 => {
                visitor.visit_enum(MapAccessDeserializer::new(MapDeserializer::new(
                    v.child_tags
                        .into_iter()
                        .map(|(key, tag)| (key, TagDeserializer(tag))),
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

impl<'de> de::Deserializer<'de> for TagDeserializer<&'de NbtCompound> {
    type Error = Error;

    forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string bytes byte_buf unit
        unit_struct seq tuple tuple_struct map struct enum identifier ignored_any
    }

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        visitor.visit_map(MapDeserializer::new(
            self.0
                .child_tags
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

impl<'de> de::Deserializer<'de> for TagDeserializer<&'de NbtTag> {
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
            NbtTag::End => visitor.visit_unit(),
            _ => self.deserialize_any(visitor),
        }
    }

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        match self.0 {
            NbtTag::String(v) => visitor.visit_borrowed_str(v),
            NbtTag::ByteArray(v) => visitor.visit_seq(SeqDeserializer::new(
                v.iter().map(|b| TagDeserializer(NbtTag::Byte(*b as i8))),
            )),
            NbtTag::IntArray(v) => visitor.visit_seq(SeqDeserializer::new(
                v.iter().map(|v| TagDeserializer(NbtTag::Int(*v))),
            )),
            NbtTag::LongArray(v) => visitor.visit_seq(SeqDeserializer::new(
                v.iter().map(|v| TagDeserializer(NbtTag::Long(*v))),
            )),
            NbtTag::List(v) => {
                visitor.visit_seq(SeqDeserializer::new(v.iter().map(TagDeserializer)))
            }
            NbtTag::Compound(v) => TagDeserializer(v).deserialize_any(visitor),
            other => TagDeserializer(other.as_number().ok_or_else(end_is_no_value)?)
                .deserialize_any(visitor),
        }
    }

    fn deserialize_bytes<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        match self.0 {
            NbtTag::ByteArray(v) => visitor.visit_borrowed_bytes(v),
            NbtTag::IntArray(v) => {
                visitor.visit_byte_buf(v.iter().flat_map(|v| v.to_be_bytes()).collect())
            }
            NbtTag::LongArray(v) => {
                visitor.visit_byte_buf(v.iter().flat_map(|v| v.to_be_bytes()).collect())
            }
            _ => self.deserialize_any(visitor),
        }
    }

    fn deserialize_byte_buf<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        self.deserialize_bytes(visitor)
    }

    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        match self.0 {
            NbtTag::End => visitor.visit_none(),
            _ => visitor.visit_some(self),
        }
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        visitor: V,
    ) -> Result<V::Value> {
        match ArrayAccess::of(name, self.0) {
            Ok(array) => visitor.visit_enum(array),
            Err(tag) => visitor.visit_newtype_struct(TagDeserializer(tag)),
        }
    }

    fn deserialize_enum<V: Visitor<'de>>(
        self,
        _name: &'static str,
        _variants: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value> {
        match self.0 {
            NbtTag::String(variant) => visitor.visit_enum(variant.as_str().into_deserializer()),
            NbtTag::Compound(v) if v.child_tags.len() == 1 => {
                visitor.visit_enum(MapAccessDeserializer::new(MapDeserializer::new(
                    v.child_tags
                        .iter()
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

pub struct ArrayAccess<T> {
    tag: T,
    variant: &'static str,
}

impl<T: Borrow<NbtTag>> ArrayAccess<T> {
    pub fn of(name: &str, tag: T) -> std::result::Result<Self, T> {
        let variant = match (name, tag.borrow()) {
            (NBT_ARRAY_TAG, NbtTag::ByteArray(_)) => NBT_BYTE_ARRAY_TAG,
            (NBT_ARRAY_TAG, NbtTag::IntArray(_)) => NBT_INT_ARRAY_TAG,
            (NBT_ARRAY_TAG, NbtTag::LongArray(_)) => NBT_LONG_ARRAY_TAG,
            _ => return Err(tag),
        };
        Ok(Self { tag, variant })
    }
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
