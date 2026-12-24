use core::fmt;

use alloc::boxed::Box;

use mcrs_minecraft_data_value::{DataKind, Held, ReadHeld, read_held};
use mcrs_minecraft_resource::ResourceLocationBuf;
use serde::de::{self, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize};

#[derive(Debug, Clone, PartialEq)]
pub enum ProviderForm<C, T> {
    Constant(C),
    Key(ResourceLocationBuf),
    Inline(Box<T>),
}

pub(crate) trait Number: Sized {
    const EXPECTING: &'static str;

    fn from_i64(value: i64) -> Option<Self>;

    fn from_u64(value: u64) -> Option<Self>;

    fn from_f64(value: f64) -> Option<Self>;

    fn from_float_tag(value: f64) -> Option<Self> {
        Self::from_f64(value)
    }
}

impl Number for i32 {
    const EXPECTING: &'static str = "an integer in the i32 range";

    fn from_i64(value: i64) -> Option<Self> {
        i32::try_from(value).ok()
    }

    fn from_u64(value: u64) -> Option<Self> {
        i32::try_from(value).ok()
    }

    fn from_f64(value: f64) -> Option<Self> {
        let integral =
            value.fract() == 0.0 && value >= f64::from(i32::MIN) && value <= f64::from(i32::MAX);
        integral.then_some(value as i32)
    }

    fn from_float_tag(value: f64) -> Option<Self> {
        Self::from_f64(value.trunc())
    }
}

impl Number for f32 {
    const EXPECTING: &'static str = "a number";

    fn from_i64(value: i64) -> Option<Self> {
        Some(value as f32)
    }

    fn from_u64(value: u64) -> Option<Self> {
        Some(value as f32)
    }

    fn from_f64(value: f64) -> Option<Self> {
        Some(value as f32)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct NumberValue<C>(pub C);

impl<'de, C: Number> Deserialize<'de> for NumberValue<C> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let of_float = if deserializer.is_human_readable() {
            C::from_f64
        } else {
            C::from_float_tag
        };
        deserializer
            .deserialize_any(NumberVisitor { of_float })
            .map(NumberValue)
    }
}

struct NumberVisitor<C> {
    of_float: fn(f64) -> Option<C>,
}

impl<C: Number> Visitor<'_> for NumberVisitor<C> {
    type Value = C;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(C::EXPECTING)
    }

    fn visit_i64<E: de::Error>(self, value: i64) -> Result<C, E> {
        C::from_i64(value).ok_or_else(|| E::invalid_value(de::Unexpected::Signed(value), &self))
    }

    fn visit_u64<E: de::Error>(self, value: u64) -> Result<C, E> {
        C::from_u64(value).ok_or_else(|| E::invalid_value(de::Unexpected::Unsigned(value), &self))
    }

    fn visit_f64<E: de::Error>(self, value: f64) -> Result<C, E> {
        (self.of_float)(value).ok_or_else(|| E::invalid_value(de::Unexpected::Float(value), &self))
    }
}

impl<'de, C: Number, T: Deserialize<'de>> Deserialize<'de> for ProviderForm<C, T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        read_held(deserializer)
    }
}

impl<'de, C: Number, T: Deserialize<'de>> ReadHeld<'de> for ProviderForm<C, T> {
    fn read_held<A: SeqAccess<'de>>(mut held: Held<A>) -> Result<Self, A::Error> {
        match held.kind() {
            DataKind::Map => held.read().map(ProviderForm::Inline),
            DataKind::String => held.read().map(ProviderForm::Key),
            _ => held
                .read()
                .map(|NumberValue(value)| ProviderForm::Constant(value)),
        }
    }
}
