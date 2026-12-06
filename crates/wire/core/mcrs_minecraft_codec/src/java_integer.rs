use std::fmt;

use serde::de::{Visitor, value};
use serde::{Deserialize, Deserializer};

macro_rules! java_integer_value {
    ($name:ident, $ty:ty) => {
        pub fn $name<'de, D: Deserializer<'de>>(d: D) -> Result<$ty, D::Error> {
            struct Value {
                wrap_floats: bool,
            }

            impl Visitor<'_> for Value {
                type Value = $ty;

                fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                    f.write_str("a number")
                }

                fn visit_i64<E: serde::de::Error>(self, v: i64) -> Result<$ty, E> {
                    Ok(v as $ty)
                }

                fn visit_u64<E: serde::de::Error>(self, v: u64) -> Result<$ty, E> {
                    Ok(v as $ty)
                }

                fn visit_f64<E: serde::de::Error>(self, v: f64) -> Result<$ty, E> {
                    if !self.wrap_floats {
                        return Ok(v as $ty);
                    }
                    let truncated = v.trunc();
                    Ok(if truncated.abs() >= 2f64.powi(127) {
                        0
                    } else {
                        truncated as i128 as $ty
                    })
                }
            }

            let wrap_floats = d.is_human_readable();
            d.deserialize_any(Value { wrap_floats })
        }
    };
}

java_integer_value!(int_value, i32);
java_integer_value!(long_value, i64);

pub fn float_value<'de, D: Deserializer<'de>>(d: D) -> Result<f32, D::Error> {
    f32::deserialize(d)
}

pub enum Number {
    I64(i64, bool),
    U64(u64, bool),
    F64(f64, bool),
}

impl<'de> Deserializer<'de> for Number {
    type Error = value::Error;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
        match self {
            Number::I64(v, _) => visitor.visit_i64(v),
            Number::U64(v, _) => visitor.visit_u64(v),
            Number::F64(v, _) => visitor.visit_f64(v),
        }
    }

    fn is_human_readable(&self) -> bool {
        match *self {
            Number::I64(_, h) | Number::U64(_, h) | Number::F64(_, h) => h,
        }
    }

    serde::forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string bytes byte_buf
        option unit unit_struct newtype_struct seq tuple tuple_struct map struct enum
        identifier ignored_any
    }
}
