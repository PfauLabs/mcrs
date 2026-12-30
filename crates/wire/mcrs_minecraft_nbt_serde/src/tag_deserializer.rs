use std::borrow::Borrow;

use serde::de::value::{MapAccessDeserializer, MapDeserializer, SeqDeserializer};
use serde::de::{self, DeserializeSeed, IntoDeserializer, Visitor};
use serde::{Deserialize, forward_to_deserialize_any};

use crate::number_tag::NumberTag;

use mcrs_minecraft_nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_nbt::{
    Error, NBT_ARRAY_TAG, NBT_BYTE_ARRAY_TAG, NBT_INT_ARRAY_TAG, NBT_LONG_ARRAY_TAG,
};

pub type Result<T> = std::result::Result<T, Error>;

pub fn from_tag<'de, T: Deserialize<'de>>(tag: NbtTag) -> Result<T> {
    let _binary = mcrs_minecraft_nbt::BinaryReadGuard::enter();
    T::deserialize(TagDeserializer(tag))
}

pub fn from_compound<'de, T: Deserialize<'de>>(compound: &'de NbtCompound) -> Result<T> {
    let _binary = mcrs_minecraft_nbt::BinaryReadGuard::enter();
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
            match NumberTag::of(&self.0) {
                Some(number) => number.$name(visitor),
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
            number => NumberTag::of(&number)
                .ok_or_else(end_is_no_value)?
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
            number => NumberTag::of(number)
                .ok_or_else(end_is_no_value)?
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

#[cfg(test)]
mod test {
    use serde::{Deserialize, Serialize};

    use super::TagDeserializer;
    use super::from_tag;
    use crate::{nbt_byte_array, nbt_int_array, nbt_long_array, to_nbt_compound};
    use mcrs_minecraft_nbt::nbt_tag::{NbtCompound, NbtTag};

    #[derive(Serialize, Deserialize, PartialEq, Debug)]
    struct Value {
        byte: i8,
        flag: bool,
        text: String,
        #[serde(serialize_with = "nbt_int_array")]
        ints: Vec<i32>,
        #[serde(serialize_with = "nbt_long_array")]
        longs: Vec<i64>,
        #[serde(serialize_with = "nbt_byte_array")]
        bytes: Vec<u8>,
        list: Vec<f32>,
        nested: Option<Box<Value>>,
        missing: Option<i32>,
        tag: NbtTag,
    }

    fn sample() -> Value {
        Value {
            byte: -3,
            flag: true,
            text: "hi".to_string(),
            ints: vec![1, -2],
            longs: vec![i64::MIN],
            bytes: vec![0, 255],
            list: vec![1.5, -2.0],
            nested: Some(Box::new(Value {
                byte: 1,
                flag: false,
                text: String::new(),
                ints: vec![],
                longs: vec![],
                bytes: vec![],
                list: vec![],
                nested: None,
                missing: Some(7),
                tag: NbtTag::List(vec![NbtTag::String("a".into()), NbtTag::Int(1)]),
            })),
            missing: None,
            tag: NbtTag::Compound(NbtCompound::new()),
        }
    }

    #[test]
    fn a_struct_round_trips_through_memory() {
        let value = sample();
        let compound = to_nbt_compound(&value).unwrap();
        assert_eq!(compound.get("ints"), Some(&NbtTag::IntArray(vec![1, -2])));
        let tag = NbtTag::Compound(compound);
        let borrowed = Value::deserialize(TagDeserializer(&tag)).unwrap();
        assert_eq!(borrowed, value);
        let read: Value = from_tag(tag).unwrap();
        assert_eq!(read, value);
    }

    #[test]
    fn a_tag_reads_back_as_itself() {
        let tag = NbtTag::Compound(to_nbt_compound(&sample()).unwrap());
        assert_eq!(from_tag::<NbtTag>(tag.clone()).unwrap(), tag);
        let list = NbtTag::List(vec![
            NbtTag::ByteArray(Box::new([1, 2])),
            NbtTag::LongArray(vec![3]),
        ]);
        assert_eq!(from_tag::<NbtTag>(list.clone()).unwrap(), list);
        assert_eq!(
            <NbtTag as Deserialize>::deserialize(TagDeserializer(&tag)).unwrap(),
            tag
        );
        assert_eq!(
            <NbtTag as Deserialize>::deserialize(TagDeserializer(&list)).unwrap(),
            list
        );
    }

    #[test]
    fn an_end_tag_is_none_and_a_mismatch_is_an_error() {
        assert_eq!(from_tag::<Option<i32>>(NbtTag::End).unwrap(), None);
        assert_eq!(from_tag::<Option<i32>>(NbtTag::Int(4)).unwrap(), Some(4));
        assert!(from_tag::<i32>(NbtTag::String("4".into())).is_err());
        assert!(from_tag::<Value>(NbtTag::Int(4)).is_err());
    }

    #[test]
    fn an_unsigned_read_keeps_the_bits_of_its_own_tag() {
        assert_eq!(from_tag::<u8>(NbtTag::Byte(-1)).unwrap(), 255);
        assert_eq!(from_tag::<u16>(NbtTag::Short(-1)).unwrap(), u16::MAX);
        assert_eq!(from_tag::<u32>(NbtTag::Int(-1)).unwrap(), u32::MAX);
        assert_eq!(from_tag::<u64>(NbtTag::Long(-1)).unwrap(), u64::MAX);
        assert_eq!(from_tag::<u32>(NbtTag::Double(1.0)).unwrap(), 1);
    }

    #[test]
    fn a_non_numeric_tag_is_no_number_of_any_type() {
        let text = || NbtTag::String("4".into());
        assert!(from_tag::<i8>(text()).is_err());
        assert!(from_tag::<i16>(text()).is_err());
        assert!(from_tag::<i32>(text()).is_err());
        assert!(from_tag::<i64>(text()).is_err());
        assert!(from_tag::<f32>(text()).is_err());
        assert!(from_tag::<f64>(text()).is_err());
        assert!(from_tag::<i32>(NbtTag::List(vec![NbtTag::Int(1)])).is_err());
        assert!(from_tag::<i64>(NbtTag::Compound(NbtCompound::new())).is_err());
    }

    #[test]
    fn an_int_is_read_from_every_numeric_tag() {
        let int = |tag| from_tag::<i32>(tag).ok();
        for (tag, expected) in [
            (NbtTag::Byte(-7), Some(-7)),
            (NbtTag::Short(-300), Some(-300)),
            (NbtTag::Int(i32::MIN), Some(i32::MIN)),
            (NbtTag::Long(-1), Some(-1)),
            (NbtTag::Long((1 << 32) + 5), None),
            (NbtTag::Long(1 << 31), None),
            (NbtTag::Double(2.9), Some(2)),
            (NbtTag::Double(-0.5), Some(0)),
            (NbtTag::Double(1e10), None),
            (NbtTag::Double(-1e10), None),
            (NbtTag::Double(f64::NAN), None),
            (NbtTag::Double(f64::INFINITY), None),
            (NbtTag::Double(f64::NEG_INFINITY), None),
            (NbtTag::Float(2.9), Some(2)),
            (NbtTag::Float(-0.5), Some(0)),
            (NbtTag::Float(3e9), None),
            (NbtTag::Float(-3e9), None),
            (NbtTag::Float(f32::NAN), None),
            (NbtTag::Float(f32::INFINITY), None),
            (NbtTag::Float(f32::NEG_INFINITY), None),
        ] {
            assert_eq!(int(tag.clone()), expected, "{tag:?}");
        }
    }
}
