use std::fmt;
use std::marker::PhantomData;

use mcrs_minecraft_nbt::{BYTE_ID, DOUBLE_ID, FLOAT_ID, INT_ID, LONG_ID, Number, SHORT_ID};
use serde::de::{self, Deserializer, Visitor};
use serde::forward_to_deserialize_any;

use crate::error::MISMATCH;

const SIZE: [u8; 16] = [0, 1, 2, 4, 8, 4, 8, 1, 0, 0, 0, 4, 8, 0, 0, 0];

#[inline(always)]
pub(crate) fn size(id: u8) -> usize {
    match SIZE.get(usize::from(id & 15)) {
        Some(&size) => size.into(),
        None => 0,
    }
}

#[inline(always)]
pub(crate) fn split_number(input: &mut &[u8], id: u8) -> Option<Number> {
    #[inline(always)]
    fn head<const N: usize>(input: &mut &[u8]) -> Option<[u8; N]> {
        let (&head, rest) = input.split_first_chunk()?;
        *input = rest;
        Some(head)
    }
    Some(match id {
        BYTE_ID => Number::Byte(i8::from_be_bytes(head(input)?)),
        SHORT_ID => Number::Short(i16::from_be_bytes(head(input)?)),
        INT_ID => Number::Int(i32::from_be_bytes(head(input)?)),
        LONG_ID => Number::Long(i64::from_be_bytes(head(input)?)),
        FLOAT_ID => Number::Float(f32::from_be_bytes(head(input)?)),
        DOUBLE_ID => Number::Double(f64::from_be_bytes(head(input)?)),
        _ => return None,
    })
}

#[derive(Clone, Copy)]
pub struct NumberDeserializer<E>(Number, PhantomData<E>);

impl<E> NumberDeserializer<E> {
    #[inline(always)]
    pub fn new(number: Number) -> Self {
        Self(number, PhantomData)
    }
}

macro_rules! convert {
    ($($method:ident $visit:ident |$scalar:ident| $value:expr;)*) => {$(
        #[inline(always)]
        fn $method<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, E> {
            let $scalar = self.0;
            visitor.$visit($value)
        }
    )*};
}

impl<'de, E: de::Error> Deserializer<'de> for NumberDeserializer<E> {
    type Error = E;

    convert! {
        deserialize_bool visit_bool |scalar| scalar.to_bool();
        deserialize_i8 visit_i8 |scalar| scalar.to_i32() as i8;
        deserialize_i16 visit_i16 |scalar| scalar.to_i32() as i16;
        deserialize_i32 visit_i32 |scalar| scalar.to_i32();
        deserialize_i64 visit_i64 |scalar| scalar.to_i64();
        deserialize_u8 visit_u8 |scalar| scalar.to_i32() as u8;
        deserialize_u16 visit_u16 |scalar| scalar.to_i32() as u16;
        deserialize_u32 visit_u32 |scalar| scalar.to_i32() as u32;
        deserialize_u64 visit_u64 |scalar| scalar.to_i64() as u64;
        deserialize_f32 visit_f32 |scalar| scalar.to_f32();
        deserialize_f64 visit_f64 |scalar| scalar.to_f64();
    }

    #[inline]
    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, E> {
        match self.0 {
            Number::Byte(value) => visitor.visit_i8(value),
            Number::Short(value) => visitor.visit_i16(value),
            Number::Int(value) => visitor.visit_i32(value),
            Number::Long(value) => visitor.visit_i64(value),
            Number::Float(_) => visitor.visit_f32(self.0.to_f32()),
            Number::Double(_) => visitor.visit_f64(self.0.to_f64()),
        }
    }

    #[inline]
    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, E> {
        visitor.visit_some(self)
    }

    #[inline]
    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        _: &'static str,
        visitor: V,
    ) -> Result<V::Value, E> {
        visitor.visit_newtype_struct(self)
    }

    #[inline]
    fn deserialize_ignored_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, E> {
        visitor.visit_unit()
    }

    fn deserialize_i128<V: Visitor<'de>>(self, _: V) -> Result<V::Value, E> {
        Err(E::custom(MISMATCH))
    }

    fn deserialize_u128<V: Visitor<'de>>(self, _: V) -> Result<V::Value, E> {
        Err(E::custom(MISMATCH))
    }

    forward_to_deserialize_any! {
        char str string bytes byte_buf unit unit_struct seq tuple tuple_struct map struct enum
        identifier
    }

    fn is_human_readable(&self) -> bool {
        false
    }
}

pub fn nbt_flag<'de, D: Deserializer<'de>>(deserializer: D) -> Result<bool, D::Error> {
    struct FlagVisitor;

    impl<'de> Visitor<'de> for FlagVisitor {
        type Value = bool;

        fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
            write!(formatter, "a boolean or the number NBT stores one as")
        }

        fn visit_bool<E: de::Error>(self, v: bool) -> Result<Self::Value, E> {
            Ok(v)
        }

        fn visit_i64<E: de::Error>(self, v: i64) -> Result<Self::Value, E> {
            Ok(v != 0)
        }

        fn visit_u64<E: de::Error>(self, v: u64) -> Result<Self::Value, E> {
            Ok(v != 0)
        }

        fn visit_f64<E: de::Error>(self, v: f64) -> Result<Self::Value, E> {
            Ok(v != 0.0)
        }

        fn visit_some<D: Deserializer<'de>>(
            self,
            deserializer: D,
        ) -> Result<Self::Value, D::Error> {
            deserializer.deserialize_any(FlagVisitor)
        }
    }

    deserializer.deserialize_any(FlagVisitor)
}

#[must_use]
pub fn whole(value: f64) -> Option<i64> {
    const BOUND: f64 = 9_223_372_036_854_775_808.0;
    (value.fract() == 0.0 && value.abs() < BOUND).then_some(value as i64)
}
