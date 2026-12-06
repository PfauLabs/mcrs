use mcrs_minecraft_codec::{NonNegativeInt, default_true, is_default};
use mcrs_minecraft_entity_data_key::registry_keys::DamageType;

use mcrs_minecraft_registries::{Refs, Resolved, registry_value};
use mcrs_minecraft_sound::Sound;
use serde::{Deserialize, Serialize};

use crate::component::consume::{
    float_default, is_one, is_zero, non_negative_float, one, positive_float, zero,
};
use mcrs_minecraft_registries::Wire;
use mcrs_minecraft_wire::{Decode, Encode, Result, VarInt};
use std::io::Write;

float_default! {
    ninety / is_ninety = 90.0f32,
}

#[registry_value]
#[derive(
    mcrs_minecraft_registries::FromWire,
    Clone,
    Debug,
    PartialEq,
    Serialize,
    Deserialize,
    Encode,
    Decode,
)]
#[serde(deny_unknown_fields)]
pub struct BlocksAttacks<M: Refs = Resolved> {
    #[serde(
        default = "zero",
        deserialize_with = "non_negative_float",
        skip_serializing_if = "is_zero"
    )]
    pub block_delay_seconds: f32,
    #[serde(
        default = "one",
        deserialize_with = "non_negative_float",
        skip_serializing_if = "is_one"
    )]
    pub disable_cooldown_scale: f32,
    #[serde(
        default = "default_reductions",
        skip_serializing_if = "is_default_reductions"
    )]
    pub damage_reductions: Vec<DamageReduction<M>>,
    #[serde(default, skip_serializing_if = "ItemDamageFunction::is_default")]
    pub item_damage: ItemDamageFunction,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bypassed_by: Option<M::Set<DamageType>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub block_sound: Option<Sound<M>>,
    #[serde(
        default,
        rename = "disabled_sound",
        skip_serializing_if = "Option::is_none"
    )]
    pub disable_sound: Option<Sound<M>>,
}

impl<M: Refs> Default for BlocksAttacks<M> {
    fn default() -> Self {
        BlocksAttacks {
            block_delay_seconds: 0.0,
            disable_cooldown_scale: 1.0,
            damage_reductions: default_reductions(),
            item_damage: ItemDamageFunction::default(),
            bypassed_by: None,
            block_sound: None,
            disable_sound: None,
        }
    }
}

fn default_reductions<M: Refs>() -> Vec<DamageReduction<M>> {
    vec![DamageReduction::default()]
}

pub(crate) fn is_default_reductions<M: Refs>(reductions: &[DamageReduction<M>]) -> bool {
    matches!(
        reductions,
        [only] if is_ninety(&only.horizontal_blocking_angle)
            && only.types.is_none()
            && is_zero(&only.base)
            && is_one(&only.factor)
    )
}

#[registry_value]
#[derive(
    mcrs_minecraft_registries::FromWire,
    Clone,
    Debug,
    PartialEq,
    Serialize,
    Deserialize,
    Encode,
    Decode,
)]
#[serde(deny_unknown_fields)]
pub struct DamageReduction<M: Refs = Resolved> {
    #[serde(
        default = "ninety",
        deserialize_with = "positive_float",
        skip_serializing_if = "is_ninety"
    )]
    pub horizontal_blocking_angle: f32,
    #[serde(default, rename = "type", skip_serializing_if = "Option::is_none")]
    pub types: Option<M::Set<DamageType>>,
    pub base: f32,
    pub factor: f32,
}

impl<M: Refs> Default for DamageReduction<M> {
    fn default() -> Self {
        DamageReduction {
            horizontal_blocking_angle: 90.0,
            types: None,
            base: 0.0,
            factor: 1.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Encode, Decode)]
#[serde(deny_unknown_fields)]
pub struct ItemDamageFunction {
    #[serde(deserialize_with = "non_negative_float")]
    pub threshold: f32,
    pub base: f32,
    pub factor: f32,
}

impl Default for ItemDamageFunction {
    fn default() -> Self {
        ItemDamageFunction {
            threshold: 1.0,
            base: 0.0,
            factor: 1.0,
        }
    }
}

impl ItemDamageFunction {
    pub(crate) fn is_default(&self) -> bool {
        is_one(&self.threshold) && is_zero(&self.base) && is_one(&self.factor)
    }
}

#[registry_value]
#[derive(
    mcrs_minecraft_registries::FromWire,
    Clone,
    Debug,
    PartialEq,
    Serialize,
    Deserialize,
    Encode,
    Decode,
)]
#[serde(deny_unknown_fields)]
pub struct PiercingWeapon<M: Refs = Resolved> {
    #[serde(
        default = "default_true",
        skip_serializing_if = "std::clone::Clone::clone"
    )]
    pub deals_knockback: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub dismounts: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sound: Option<Sound<M>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hit_sound: Option<Sound<M>>,
}

impl<M: Refs> Default for PiercingWeapon<M> {
    fn default() -> Self {
        PiercingWeapon {
            deals_knockback: true,
            dismounts: false,
            sound: None,
            hit_sound: None,
        }
    }
}

#[registry_value]
#[derive(mcrs_minecraft_registries::FromWire, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KineticWeapon<M: Refs = Resolved> {
    #[serde(default = "ten", skip_serializing_if = "is_ten")]
    pub contact_cooldown_ticks: NonNegativeInt,
    #[serde(default, skip_serializing_if = "is_default")]
    pub delay_ticks: NonNegativeInt,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dismount_conditions: Option<KineticCondition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub knockback_conditions: Option<KineticCondition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub damage_conditions: Option<KineticCondition>,
    #[serde(default = "zero", skip_serializing_if = "is_zero")]
    pub forward_movement: f32,
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub damage_multiplier: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sound: Option<Sound<M>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hit_sound: Option<Sound<M>>,
}

fn ten() -> NonNegativeInt {
    mcrs_minecraft_codec::Bounded(10)
}

pub(crate) fn is_ten(ticks: &NonNegativeInt) -> bool {
    ticks.0 == 10
}

impl<M: Refs> Default for KineticWeapon<M> {
    fn default() -> Self {
        KineticWeapon {
            contact_cooldown_ticks: ten(),
            delay_ticks: mcrs_minecraft_codec::Bounded(0),
            dismount_conditions: None,
            knockback_conditions: None,
            damage_conditions: None,
            forward_movement: 0.0,
            damage_multiplier: 1.0,
            sound: None,
            hit_sound: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KineticCondition {
    pub max_duration_ticks: NonNegativeInt,
    #[serde(default = "zero", skip_serializing_if = "is_zero")]
    pub min_speed: f32,
    #[serde(default = "zero", skip_serializing_if = "is_zero")]
    pub min_relative_speed: f32,
}

impl Encode for KineticWeapon<Wire> {
    fn encode(&self, mut w: impl Write) -> Result<()> {
        VarInt(self.contact_cooldown_ticks.0).encode(&mut w)?;
        VarInt(self.delay_ticks.0).encode(&mut w)?;
        self.dismount_conditions.encode(&mut w)?;
        self.knockback_conditions.encode(&mut w)?;
        self.damage_conditions.encode(&mut w)?;
        self.forward_movement.encode(&mut w)?;
        self.damage_multiplier.encode(&mut w)?;
        self.sound.encode(&mut w)?;
        self.hit_sound.encode(w)
    }
}

impl Decode<'_> for KineticWeapon<Wire> {
    fn decode(r: &mut &[u8]) -> Result<Self> {
        Ok(KineticWeapon {
            contact_cooldown_ticks: mcrs_minecraft_codec::Bounded(VarInt::decode(r)?.0),
            delay_ticks: mcrs_minecraft_codec::Bounded(VarInt::decode(r)?.0),
            dismount_conditions: Option::decode(r)?,
            knockback_conditions: Option::decode(r)?,
            damage_conditions: Option::decode(r)?,
            forward_movement: f32::decode(r)?,
            damage_multiplier: f32::decode(r)?,
            sound: Option::decode(r)?,
            hit_sound: Option::decode(r)?,
        })
    }
}

impl Encode for KineticCondition {
    fn encode(&self, mut w: impl Write) -> Result<()> {
        VarInt(self.max_duration_ticks.0).encode(&mut w)?;
        self.min_speed.encode(&mut w)?;
        self.min_relative_speed.encode(w)
    }
}

impl Decode<'_> for KineticCondition {
    fn decode(r: &mut &[u8]) -> Result<Self> {
        Ok(KineticCondition {
            max_duration_ticks: mcrs_minecraft_codec::Bounded(VarInt::decode(r)?.0),
            min_speed: f32::decode(r)?,
            min_relative_speed: f32::decode(r)?,
        })
    }
}
