use std::borrow::Cow;

use serde::de::value::{BorrowedStrDeserializer, MapAccessDeserializer, SeqDeserializer};
use serde::de::{self, DeserializeSeed, IntoDeserializer, Visitor};
use serde::{Deserialize, forward_to_deserialize_any};

use mcrs_minecraft_nbt::{
    CompoundRef, Error, Kind, NBT_ARRAY_TAG, NBT_BYTE_ARRAY_TAG, NBT_COMPOUND_TAG,
    NBT_INT_ARRAY_TAG, NBT_LONG_ARRAY_TAG, Number, TagRef, TextRef,
};

use crate::number::NumberDeserializer;

pub type Result<T> = std::result::Result<T, Error>;

pub fn from_compound<'de, T: Deserialize<'de>>(compound: impl Into<CompoundRef<'de>>) -> Result<T> {
    T::deserialize(TagDeserializer(compound.into()))
}

pub fn from_tag<'de, T: Deserialize<'de>>(tag: impl Into<TagRef<'de>>) -> Result<T> {
    T::deserialize(TagDeserializer(tag.into()))
}

#[derive(Debug)]
pub struct TagDeserializer<T>(pub T);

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

impl<'de> de::Deserializer<'de> for TagDeserializer<CompoundRef<'de>> {
    type Error = Error;

    forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string bytes byte_buf unit
        unit_struct seq tuple tuple_struct map struct enum identifier ignored_any
    }

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        visitor.visit_map(Entries {
            iter: self.0.iter(),
            entry: None,
        })
    }

    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        visitor.visit_some(self)
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        visitor: V,
    ) -> Result<V::Value> {
        match TagRef::Compound(self.0).encoded() {
            Some(encoded) if name == NBT_COMPOUND_TAG => {
                visitor.visit_borrowed_bytes(encoded.payload())
            }
            _ => visitor.visit_newtype_struct(self),
        }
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
        self.deserialize_any(visitor)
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
            TagRef::Byte(v) => visitor.visit_i8(v),
            TagRef::Short(v) => visitor.visit_i16(v),
            TagRef::Int(v) => visitor.visit_i32(v),
            TagRef::Long(v) => visitor.visit_i64(v),
            TagRef::Float(v) => NumberDeserializer::new(Number::Float(v)).deserialize_any(visitor),
            TagRef::Double(v) => {
                NumberDeserializer::new(Number::Double(v)).deserialize_any(visitor)
            }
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
        visitor.visit_some(self)
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        visitor: V,
    ) -> Result<V::Value> {
        if let TagRef::Compound(held) = self.0
            && name == NBT_COMPOUND_TAG
        {
            return TagDeserializer(held).deserialize_newtype_struct(name, visitor);
        }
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
            TagRef::Compound(v) if v.iter().take(2).count() == 1 => {
                visitor.visit_enum(MapAccessDeserializer::new(Entries {
                    iter: v.iter(),
                    entry: None,
                }))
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

struct Entries<'de, I> {
    iter: I,
    entry: Option<(TextRef<'de>, TagRef<'de>)>,
}

impl<'de, I: Iterator<Item = (TextRef<'de>, TagRef<'de>)>> de::MapAccess<'de> for Entries<'de, I> {
    type Error = Error;

    #[inline]
    fn next_key_seed<K: DeserializeSeed<'de>>(&mut self, seed: K) -> Result<Option<K::Value>> {
        self.entry = self.iter.next();
        let Some((key, _)) = &self.entry else {
            return Ok(None);
        };
        match key.as_str() {
            Cow::Borrowed(key) => seed.deserialize(BorrowedStrDeserializer::new(key)),
            Cow::Owned(key) => seed.deserialize(key.into_deserializer()),
        }
        .map(Some)
    }

    #[inline]
    fn next_value_seed<V: DeserializeSeed<'de>>(&mut self, seed: V) -> Result<V::Value> {
        let Some((_, value)) = self.entry else {
            return Err(de::Error::custom("a value is read after its key"));
        };
        seed.deserialize(TagDeserializer(value))
    }

    fn size_hint(&self) -> Option<usize> {
        self.iter.size_hint().1
    }
}

fn visit_text<'de, V: Visitor<'de>>(text: TextRef<'de>, visitor: V) -> Result<V::Value> {
    match text.as_str() {
        Cow::Borrowed(text) => visitor.visit_borrowed_str(text),
        Cow::Owned(text) => visitor.visit_string(text),
    }
}

fn array_name(name: &str, kind: Kind) -> Option<&'static str> {
    let variant = match kind {
        Kind::ByteArray => NBT_BYTE_ARRAY_TAG,
        Kind::IntArray => NBT_INT_ARRAY_TAG,
        Kind::LongArray => NBT_LONG_ARRAY_TAG,
        _ => return None,
    };
    (name == NBT_ARRAY_TAG).then_some(variant)
}

struct ArrayAccess<'de> {
    tag: TagRef<'de>,
    variant: &'static str,
}

impl<'de> de::EnumAccess<'de> for ArrayAccess<'de> {
    type Error = Error;
    type Variant = Self;

    fn variant_seed<V: DeserializeSeed<'de>>(self, seed: V) -> Result<(V::Value, Self)> {
        let variant = seed.deserialize(self.variant.into_deserializer())?;
        Ok((variant, self))
    }
}

impl<'de> de::VariantAccess<'de> for ArrayAccess<'de> {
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
