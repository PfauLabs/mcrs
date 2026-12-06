use std::fmt;

use serde::de::{SeqAccess, Visitor, value};
use serde::{Deserialize, Deserializer, Serialize, Serializer, de};

use crate::color_int::argb_from_floats;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct HexRgb(pub u32);

impl HexRgb {
    pub const fn of(packed: i32) -> Self {
        HexRgb(packed as u32 & 0x00FF_FFFF)
    }
}

impl Serialize for HexRgb {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(&format_args!("#{:06x}", self.0))
    }
}

impl<'de> Deserialize<'de> for HexRgb {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct HexVisitor;

        impl<'de> Visitor<'de> for HexVisitor {
            type Value = HexRgb;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("`#rrggbb`, a packed int or three float channels")
            }

            fn visit_str<E: de::Error>(self, v: &str) -> Result<HexRgb, E> {
                v.strip_prefix('#')
                    .filter(|hex| hex.len() == 6)
                    .and_then(|hex| u32::from_str_radix(hex, 16).ok())
                    .map(HexRgb)
                    .ok_or_else(|| E::custom(format!("{v} is not a `#rrggbb` colour")))
            }

            fn visit_i64<E: de::Error>(self, v: i64) -> Result<HexRgb, E> {
                Ok(HexRgb::of(v as i32))
            }

            fn visit_u64<E: de::Error>(self, v: u64) -> Result<HexRgb, E> {
                Ok(HexRgb::of(v as i32))
            }

            fn visit_seq<A: SeqAccess<'de>>(self, seq: A) -> Result<HexRgb, A::Error> {
                let [r, g, b] = <[f32; 3]>::deserialize(value::SeqAccessDeserializer::new(seq))?;
                Ok(HexRgb::of(argb_from_floats(1.0, r, g, b)))
            }
        }

        deserializer.deserialize_any(HexVisitor)
    }
}
