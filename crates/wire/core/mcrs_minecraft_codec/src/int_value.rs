use std::fmt;
use std::ops::RangeInclusive;

use mcrs_minecraft_nbt_serde::whole;
use serde::Deserializer;
use serde::de::{Error, Unexpected, Visitor};

pub fn int_value<'de, D: Deserializer<'de>>(d: D) -> Result<i32, D::Error> {
    ranged_value(d, i64::from(i32::MIN)..=i64::from(i32::MAX)).map(|v| v as i32)
}

pub fn color_value<'de, D: Deserializer<'de>>(d: D) -> Result<i32, D::Error> {
    ranged_value(d, i64::from(i32::MIN)..=i64::from(u32::MAX)).map(|v| v as i32)
}

pub(crate) fn ranged_value<'de, D: Deserializer<'de>>(
    d: D,
    range: RangeInclusive<i64>,
) -> Result<i64, D::Error> {
    struct Value {
        cut_fraction: bool,
        range: RangeInclusive<i64>,
    }

    impl Visitor<'_> for Value {
        type Value = i64;

        fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
            let (min, max) = (self.range.start(), self.range.end());
            write!(f, "an integer from {min} to {max}")
        }

        fn visit_i8<E: Error>(self, v: i8) -> Result<i64, E> {
            let unsigned_byte = *self.range.start() == 0 && *self.range.end() == i64::from(u8::MAX);
            if unsigned_byte {
                return Ok(v.cast_unsigned().into());
            }
            self.visit_i64(v.into())
        }

        fn visit_i64<E: Error>(self, v: i64) -> Result<i64, E> {
            Some(v)
                .filter(|v| self.range.contains(v))
                .ok_or_else(|| E::invalid_value(Unexpected::Signed(v), &self))
        }

        fn visit_u64<E: Error>(self, v: u64) -> Result<i64, E> {
            i64::try_from(v)
                .ok()
                .filter(|v| self.range.contains(v))
                .ok_or_else(|| E::invalid_value(Unexpected::Unsigned(v), &self))
        }

        fn visit_f64<E: Error>(self, v: f64) -> Result<i64, E> {
            whole(if self.cut_fraction { v.trunc() } else { v })
                .filter(|v| self.range.contains(v))
                .ok_or_else(|| E::invalid_value(Unexpected::Float(v), &self))
        }
    }

    let cut_fraction = !d.is_human_readable();
    d.deserialize_any(Value {
        cut_fraction,
        range,
    })
}

pub fn cut_int_value<'de, D: Deserializer<'de>>(d: D) -> Result<i32, D::Error> {
    struct Value {
        wrap_floats: bool,
    }

    impl Visitor<'_> for Value {
        type Value = i32;

        fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
            f.write_str("a number")
        }

        fn visit_i64<E: Error>(self, v: i64) -> Result<i32, E> {
            Ok(v as i32)
        }

        fn visit_u64<E: Error>(self, v: u64) -> Result<i32, E> {
            Ok(v as i32)
        }

        fn visit_f64<E: Error>(self, v: f64) -> Result<i32, E> {
            if !self.wrap_floats {
                return Ok(v as i32);
            }
            let truncated = v.trunc();
            Ok(if truncated.abs() >= 2f64.powi(127) {
                0
            } else {
                truncated as i128 as i32
            })
        }
    }

    let wrap_floats = d.is_human_readable();
    d.deserialize_any(Value { wrap_floats })
}
