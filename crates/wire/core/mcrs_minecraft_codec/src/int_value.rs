use std::fmt;

use mcrs_minecraft_data_value::whole;
use serde::Deserializer;
use serde::de::{Error, Unexpected, Visitor};

pub fn int_value<'de, D: Deserializer<'de>>(d: D) -> Result<i32, D::Error> {
    struct Value {
        exact: bool,
    }

    impl Visitor<'_> for Value {
        type Value = i32;

        fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
            f.write_str("an integer in the i32 range")
        }

        fn visit_i64<E: Error>(self, v: i64) -> Result<i32, E> {
            if !self.exact {
                return Ok(v as i32);
            }
            i32::try_from(v).map_err(|_| E::invalid_value(Unexpected::Signed(v), &self))
        }

        fn visit_u64<E: Error>(self, v: u64) -> Result<i32, E> {
            if !self.exact {
                return Ok(v as i32);
            }
            i32::try_from(v).map_err(|_| E::invalid_value(Unexpected::Unsigned(v), &self))
        }

        fn visit_f64<E: Error>(self, v: f64) -> Result<i32, E> {
            if !self.exact {
                return Ok(v as i32);
            }
            whole(v)
                .and_then(|v| i32::try_from(v).ok())
                .ok_or_else(|| E::invalid_value(Unexpected::Float(v), &self))
        }
    }

    let exact = d.is_human_readable();
    d.deserialize_any(Value { exact })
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
