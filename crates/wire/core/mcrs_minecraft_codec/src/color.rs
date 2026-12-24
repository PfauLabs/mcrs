use mcrs_minecraft_dispatch::SeqFormDeserializer;
use mcrs_minecraft_wire::Hex;
use serde::de::{self, Error as _, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;

use crate::java_integer::{Number, int_value};

pub(crate) fn argb_from_floats(a: f32, r: f32, g: f32, b: f32) -> i32 {
    let channel = |v: f32| (v * 255.0).floor() as i32 & 0xFF;
    (channel(a) << 24) | (channel(r) << 16) | (channel(g) << 8) | channel(b)
}

macro_rules! color_int {
    ($(#[$meta:meta])* $name:ident, $channels:literal, $from:expr) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
        #[derive(mcrs_minecraft_wire::Encode, mcrs_minecraft_wire::Decode)]
        pub struct $name(pub i32);

        impl Serialize for $name {
            fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
                s.serialize_i32(self.0)
            }
        }

        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                struct ColorVisitor(bool);

                impl<'de> Visitor<'de> for ColorVisitor {
                    type Value = $name;

                    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                        write!(f, "an int or {} color channels", $channels)
                    }

                    fn visit_i64<E: serde::de::Error>(self, v: i64) -> Result<$name, E> {
                        int_value(Number::I64(v, self.0)).map($name).map_err(E::custom)
                    }

                    fn visit_u64<E: serde::de::Error>(self, v: u64) -> Result<$name, E> {
                        int_value(Number::U64(v, self.0)).map($name).map_err(E::custom)
                    }

                    fn visit_f64<E: serde::de::Error>(self, v: f64) -> Result<$name, E> {
                        int_value(Number::F64(v, self.0)).map($name).map_err(E::custom)
                    }

                    fn visit_seq<A: SeqAccess<'de>>(self, seq: A) -> Result<$name, A::Error> {
                        let channels: Vec<f32> =
                            Vec::deserialize(SeqFormDeserializer::new(seq, self.0))?;
                        let channels: [f32; $channels] = channels.try_into().map_err(|c: Vec<f32>| {
                            A::Error::custom(format_args!(
                                "expected {} color channels, got {}",
                                $channels,
                                c.len()
                            ))
                        })?;
                        Ok($name($from(channels)))
                    }
                }

                let human_readable = d.is_human_readable();
                d.deserialize_any(ColorVisitor(human_readable))
            }
        }
    };
}

color_int!(RgbInt, 3, |[r, g, b]: [f32; 3]| argb_from_floats(
    1.0, r, g, b
));

color_int!(ArgbInt, 4, |[r, g, b, a]: [f32; 4]| argb_from_floats(
    a, r, g, b
));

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
        struct HexVisitor(bool);

        impl<'de> Visitor<'de> for HexVisitor {
            type Value = HexRgb;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("`#rrggbb`, a packed int or three float channels")
            }

            fn visit_str<E: de::Error>(self, v: &str) -> Result<HexRgb, E> {
                v.strip_prefix('#')
                    .filter(|hex| hex.len() == 6)
                    .map(|hex| hex.strip_prefix('+').unwrap_or(hex))
                    .and_then(Hex::parse_u32)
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
                let [r, g, b] = <[f32; 3]>::deserialize(SeqFormDeserializer::new(seq, self.0))?;
                Ok(HexRgb::of(argb_from_floats(1.0, r, g, b)))
            }
        }

        let human_readable = deserializer.is_human_readable();
        deserializer.deserialize_any(HexVisitor(human_readable))
    }
}
