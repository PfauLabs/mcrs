use std::fmt;

use serde::Deserializer;
use serde::de::Visitor;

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
