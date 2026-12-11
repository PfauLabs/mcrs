use mcrs_minecraft_resource::ResourceLocationBuf;
use std::collections::BTreeMap;
use std::ops::Not;

use mcrs_minecraft_codec::{Bounded, NonNegativeInt, default_true, is_true};
use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize};

use crate::component::common;
use crate::component::consume::{
    checked_float, float_default, is_one, is_zero, non_negative_float, one, unit_float, zero,
};
use crate::dialog::positive_float;
use mcrs_minecraft_codec::RgbInt;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_wire::{Decode, Encode, Result, VarInt};

float_default! {
    speed_multiplier / is_speed_multiplier = 0.2f32,
    three / is_three = 3.0f32,
    five / is_five = 5.0f32,
    hitbox_margin / is_hitbox_margin = 0.3f32,
}

checked_float! {
    mob_factor: v in 0.0 is_ge 2.0 => "Value {v} outside of range [0.0:2.0]",
    reach: v in 0.0 is_ge 64.0 => "Value must be within range [0.0;64.0]: {v}",
    margin: v in 0.0 is_ge 1.0 => "Value must be within range [0.0;1.0]: {v}",
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Encode, Decode)]
#[serde(deny_unknown_fields)]
pub struct UseEffects {
    #[serde(default, skip_serializing_if = "Not::not")]
    pub can_sprint: bool,
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub interact_vibrations: bool,
    #[serde(
        default = "speed_multiplier",
        deserialize_with = "unit_float",
        skip_serializing_if = "is_speed_multiplier"
    )]
    pub speed_multiplier: f32,
}

impl Default for UseEffects {
    fn default() -> Self {
        UseEffects {
            can_sprint: false,
            interact_vibrations: true,
            speed_multiplier: 0.2,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize, Encode, Decode)]
#[serde(deny_unknown_fields)]
pub struct CustomModelData {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub floats: Vec<f32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub flags: Vec<bool>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub strings: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub colors: Vec<RgbInt>,
}

fn distinct(kinds: Vec<DataComponentType>) -> Vec<DataComponentType> {
    let mut seen = Vec::with_capacity(kinds.len());
    for kind in kinds {
        if !seen.contains(&kind) {
            seen.push(kind);
        }
    }
    seen
}

fn distinct_kinds<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<DataComponentType>, D::Error> {
    Vec::<ResourceLocationBuf>::deserialize(d)?
        .iter()
        .map(|id| {
            DataComponentType::read(id.as_str()).ok_or_else(|| {
                D::Error::custom(format_args!(
                    "Unknown registry key in ResourceKey[minecraft:root / minecraft:data_component_type]: {id}"
                ))
            })
        })
        .collect::<Result<_, _>>()
        .map(distinct)
}

#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TooltipDisplay {
    #[serde(default, skip_serializing_if = "Not::not")]
    pub hide_tooltip: bool,
    #[serde(
        default,
        deserialize_with = "distinct_kinds",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub hidden_components: Vec<DataComponentType>,
}

impl TooltipDisplay {
    pub fn new(hide_tooltip: bool, hidden_components: Vec<DataComponentType>) -> Self {
        TooltipDisplay {
            hide_tooltip,
            hidden_components: distinct(hidden_components),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Food {
    pub nutrition: NonNegativeInt,
    pub saturation: f32,
    #[serde(default, skip_serializing_if = "Not::not")]
    pub can_always_eat: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Encode, Decode)]
#[serde(deny_unknown_fields)]
pub struct UseCooldown {
    #[serde(deserialize_with = "positive_float")]
    pub seconds: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cooldown_group: Option<ResourceLocationBuf>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Weapon {
    #[serde(default = "common::one", skip_serializing_if = "common::is_one")]
    pub item_damage_per_attack: NonNegativeInt,
    #[serde(
        default = "zero",
        deserialize_with = "non_negative_float",
        skip_serializing_if = "is_zero"
    )]
    pub disable_blocking_for_seconds: f32,
}

impl Default for Weapon {
    fn default() -> Self {
        Weapon {
            item_damage_per_attack: common::one(),
            disable_blocking_for_seconds: 0.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Encode, Decode)]
#[serde(deny_unknown_fields)]
pub struct AttackRange {
    #[serde(
        default = "zero",
        deserialize_with = "reach",
        skip_serializing_if = "is_zero"
    )]
    pub min_reach: f32,
    #[serde(
        default = "three",
        deserialize_with = "reach",
        skip_serializing_if = "is_three"
    )]
    pub max_reach: f32,
    #[serde(
        default = "zero",
        deserialize_with = "reach",
        skip_serializing_if = "is_zero"
    )]
    pub min_creative_reach: f32,
    #[serde(
        default = "five",
        deserialize_with = "reach",
        skip_serializing_if = "is_five"
    )]
    pub max_creative_reach: f32,
    #[serde(
        default = "hitbox_margin",
        deserialize_with = "margin",
        skip_serializing_if = "is_hitbox_margin"
    )]
    pub hitbox_margin: f32,
    #[serde(
        default = "one",
        deserialize_with = "mob_factor",
        skip_serializing_if = "is_one"
    )]
    pub mob_factor: f32,
}

impl Default for AttackRange {
    fn default() -> Self {
        AttackRange {
            min_reach: 0.0,
            max_reach: 3.0,
            min_creative_reach: 0.0,
            max_creative_reach: 5.0,
            hitbox_margin: 0.3,
            mob_factor: 1.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize, Encode, Decode)]
#[serde(transparent)]
pub struct BlockState(pub BTreeMap<String, String>);

impl Encode for TooltipDisplay {
    fn encode(&self, mut w: impl std::io::Write) -> Result<()> {
        self.hide_tooltip.encode(&mut w)?;
        self.hidden_components.encode(w)
    }
}

impl Decode<'_> for TooltipDisplay {
    fn decode(r: &mut &[u8]) -> Result<Self> {
        Ok(TooltipDisplay::new(bool::decode(r)?, Vec::decode(r)?))
    }
}

impl Encode for Food {
    fn encode(&self, mut w: impl std::io::Write) -> Result<()> {
        VarInt(self.nutrition.0).encode(&mut w)?;
        self.saturation.encode(&mut w)?;
        self.can_always_eat.encode(w)
    }
}

impl Decode<'_> for Food {
    fn decode(r: &mut &[u8]) -> Result<Self> {
        Ok(Food {
            nutrition: Bounded(VarInt::decode(r)?.0),
            saturation: f32::decode(r)?,
            can_always_eat: bool::decode(r)?,
        })
    }
}

impl Encode for Weapon {
    fn encode(&self, mut w: impl std::io::Write) -> Result<()> {
        VarInt(self.item_damage_per_attack.0).encode(&mut w)?;
        self.disable_blocking_for_seconds.encode(w)
    }
}

impl Decode<'_> for Weapon {
    fn decode(r: &mut &[u8]) -> Result<Self> {
        Ok(Weapon {
            item_damage_per_attack: Bounded(VarInt::decode(r)?.0),
            disable_blocking_for_seconds: f32::decode(r)?,
        })
    }
}
