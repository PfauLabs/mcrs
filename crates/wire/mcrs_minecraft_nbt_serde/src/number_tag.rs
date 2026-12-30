use mcrs_minecraft_nbt::Error;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use serde::de::Visitor;
use serde::{Deserializer, forward_to_deserialize_any};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum NumberTag {
    Byte(i8),
    Short(i16),
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
}

impl NumberTag {
    #[must_use]
    pub fn of(tag: &NbtTag) -> Option<Self> {
        Some(match *tag {
            NbtTag::Byte(v) => Self::Byte(v),
            NbtTag::Short(v) => Self::Short(v),
            NbtTag::Int(v) => Self::Int(v),
            NbtTag::Long(v) => Self::Long(v),
            NbtTag::Float(v) => Self::Float(v),
            NbtTag::Double(v) => Self::Double(v),
            _ => return None,
        })
    }

    fn integer(self) -> Option<i64> {
        match self {
            Self::Byte(v) => Some(v.into()),
            Self::Short(v) => Some(v.into()),
            Self::Int(v) => Some(v.into()),
            Self::Long(v) => Some(v),
            Self::Float(v) => whole(f64::from(v).trunc()),
            Self::Double(v) => whole(v.trunc()),
        }
    }
}

#[must_use]
pub fn whole(value: f64) -> Option<i64> {
    const BOUND: f64 = 9_223_372_036_854_775_808.0;
    (value.fract() == 0.0 && value.abs() < BOUND).then_some(value as i64)
}

macro_rules! numeric_read {
    ($name:ident, $visit:ident, $target:ty) => {
        fn $name<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
            match self {
                Self::Byte(v) => visitor.$visit(v as $target),
                Self::Short(v) => visitor.$visit(v as $target),
                Self::Int(v) => visitor.$visit(v as $target),
                Self::Long(v) => visitor.$visit(v as $target),
                Self::Float(v) => visitor.$visit(v as $target),
                Self::Double(v) => visitor.$visit(v as $target),
            }
        }
    };
}

macro_rules! signed_read {
    ($name:ident) => {
        fn $name<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
            match self.integer() {
                Some(value) => visitor.visit_i64(value),
                None => self.deserialize_any(visitor),
            }
        }
    };
}

macro_rules! unsigned_read {
    ($name:ident, $tag:ident, $visit:ident, $target:ty) => {
        fn $name<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
            match self {
                Self::$tag(v) => visitor.$visit(v as $target),
                other => other.deserialize_i64(visitor),
            }
        }
    };
}

impl<'de> Deserializer<'de> for NumberTag {
    type Error = Error;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        match self {
            Self::Byte(v) => visitor.visit_i8(v),
            Self::Short(v) => visitor.visit_i16(v),
            Self::Int(v) => visitor.visit_i32(v),
            Self::Long(v) => visitor.visit_i64(v),
            Self::Float(v) => visitor.visit_f32(v),
            Self::Double(v) => visitor.visit_f64(v),
        }
    }

    fn deserialize_bool<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        visitor.visit_bool(match self {
            Self::Byte(v) => v != 0,
            Self::Short(v) => v != 0,
            Self::Int(v) => v != 0,
            Self::Long(v) => v != 0,
            Self::Float(v) => v != 0.0,
            Self::Double(v) => v != 0.0,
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

    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        visitor.visit_some(self)
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        _name: &'static str,
        visitor: V,
    ) -> Result<V::Value, Error> {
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
