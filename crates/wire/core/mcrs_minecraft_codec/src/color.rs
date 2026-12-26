use mcrs_minecraft_data_value::{DataKind, DataValue, DataValueRef, ReadError};
use mcrs_minecraft_wire::Hex;
use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::int_value::{color_value, cut_int_value};

type NumberRead = fn(DataValueRef<'_>) -> Result<i32, ReadError>;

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

        impl $name {
            pub fn deserialize_cut<'de, D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                Self::read(d, |value| cut_int_value(value.into_deserializer()))
            }

            fn read<'de, D: Deserializer<'de>>(d: D, number: NumberRead) -> Result<Self, D::Error> {
                let value = DataValue::deserialize(d)?;
                if value.as_ref().kind() != DataKind::List {
                    return number(value.as_ref()).map($name).map_err(D::Error::custom);
                }
                let channels: Vec<f32> = value.read()?;
                let channels: [f32; $channels] = channels.try_into().map_err(|c: Vec<f32>| {
                    D::Error::custom(format_args!(
                        "expected {} color channels, got {}",
                        $channels,
                        c.len()
                    ))
                })?;
                Ok($name($from(channels)))
            }
        }

        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                Self::read(d, |value| color_value(value.into_deserializer()))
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
        let value = DataValue::deserialize(deserializer)?;
        if let Some(text) = value.as_ref().as_str() {
            return text
                .strip_prefix('#')
                .filter(|hex| hex.len() == 6)
                .map(|hex| hex.strip_prefix('+').unwrap_or(hex))
                .and_then(Hex::parse_u32)
                .map(HexRgb)
                .ok_or_else(|| D::Error::custom(format!("{text} is not a `#rrggbb` colour")));
        }
        if value.as_ref().kind() == DataKind::List {
            let [r, g, b] = value.read::<[f32; 3], D::Error>()?;
            return Ok(HexRgb::of(argb_from_floats(1.0, r, g, b)));
        }
        color_value(value.as_ref().into_deserializer())
            .map(HexRgb::of)
            .map_err(D::Error::custom)
    }
}
