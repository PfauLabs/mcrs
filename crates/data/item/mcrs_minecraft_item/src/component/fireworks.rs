use std::ops::Not;

use mcrs_minecraft_codec::is_default;
use serde::ser::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::component::book::size_limited;
use crate::component::common::{ordinal_enum, unsigned_byte};
use crate::wire::ordinal_enum_wire;
use mcrs_minecraft_wire::Bounded;
use mcrs_minecraft_wire::{Decode, Encode, Result, VarInt};
use std::io::Write;

ordinal_enum! {
    FireworkShape { SmallBall, LargeBall, Star, Creeper, Burst }
}

fn int_list<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<i32>, D::Error> {
    Ok(
        Vec::<mcrs_minecraft_codec::Bounded<{ i32::MIN }, { i32::MAX }>>::deserialize(d)?
            .into_iter()
            .map(|v| v.0)
            .collect(),
    )
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FireworkExplosion {
    pub shape: FireworkShape,
    #[serde(
        default,
        deserialize_with = "int_list",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub colors: Vec<i32>,
    #[serde(
        default,
        deserialize_with = "int_list",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub fade_colors: Vec<i32>,
    #[serde(default, skip_serializing_if = "Not::not")]
    pub has_trail: bool,
    #[serde(default, skip_serializing_if = "Not::not")]
    pub has_twinkle: bool,
}

impl Default for FireworkExplosion {
    fn default() -> Self {
        FireworkExplosion {
            shape: FireworkShape::SmallBall,
            colors: Vec::new(),
            fade_colors: Vec::new(),
            has_trail: false,
            has_twinkle: false,
        }
    }
}

pub const MAX_EXPLOSIONS: usize = 256;

fn flight_duration<'de, D: Deserializer<'de>>(d: D) -> Result<i32, D::Error> {
    unsigned_byte(d).map(|b| i32::from(b as u8))
}

fn unsigned_byte_tag<S: Serializer>(value: &i32, s: S) -> Result<S::Ok, S::Error> {
    if *value > 255 {
        return Err(S::Error::custom(format_args!(
            "Unsigned byte was too large: {value} > 255"
        )));
    }
    s.serialize_i8(*value as i8)
}

fn no_explosions(explosions: &Bounded<Vec<FireworkExplosion>, MAX_EXPLOSIONS>) -> bool {
    explosions.0.is_empty()
}

#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fireworks {
    #[serde(
        default,
        deserialize_with = "flight_duration",
        serialize_with = "unsigned_byte_tag",
        skip_serializing_if = "is_default"
    )]
    pub flight_duration: i32,
    #[serde(
        default,
        deserialize_with = "size_limited",
        skip_serializing_if = "no_explosions"
    )]
    pub explosions: Bounded<Vec<FireworkExplosion>, MAX_EXPLOSIONS>,
}

ordinal_enum_wire!(FireworkShape);

impl Encode for FireworkExplosion {
    fn encode(&self, mut w: impl Write) -> Result<()> {
        self.shape.encode(&mut w)?;
        self.colors.encode(&mut w)?;
        self.fade_colors.encode(&mut w)?;
        self.has_trail.encode(&mut w)?;
        self.has_twinkle.encode(w)
    }
}

impl Decode<'_> for FireworkExplosion {
    fn decode(r: &mut &[u8]) -> Result<Self> {
        Ok(FireworkExplosion {
            shape: FireworkShape::decode(r)?,
            colors: Vec::decode(r)?,
            fade_colors: Vec::decode(r)?,
            has_trail: bool::decode(r)?,
            has_twinkle: bool::decode(r)?,
        })
    }
}

impl Encode for Fireworks {
    fn encode(&self, mut w: impl Write) -> Result<()> {
        VarInt(self.flight_duration).encode(&mut w)?;
        self.explosions.encode(w)
    }
}

impl Decode<'_> for Fireworks {
    fn decode(r: &mut &[u8]) -> Result<Self> {
        Ok(Fireworks {
            flight_duration: VarInt::decode(r)?.0,
            explosions: Bounded::decode(r)?,
        })
    }
}
