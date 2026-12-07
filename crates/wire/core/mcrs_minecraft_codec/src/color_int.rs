use serde::de::{Error as _, SeqAccess, Visitor, value};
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
                            Vec::deserialize(value::SeqAccessDeserializer::new(seq))?;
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
