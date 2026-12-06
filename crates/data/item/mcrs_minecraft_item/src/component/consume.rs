use mcrs_minecraft_core::codec::default_true;
use mcrs_minecraft_mob_effect_key::mob_effect_keys::MobEffect;
use mcrs_minecraft_nbt::nbt_flag;
use mcrs_minecraft_registries::{Refs, Resolved, dispatch, registry_value};
use serde::{Deserialize, Deserializer, Serialize};

use crate::component::common::{ItemUseAnimation, MobEffectInstance};
use mcrs_minecraft_item_component_key::consume_effect_type_keys::ConsumeEffectType;
use mcrs_minecraft_registries::Wire;
use mcrs_minecraft_registries::{decode_registry_id, encode_registry_id};
use mcrs_minecraft_sound::Sound;
use mcrs_minecraft_wire::{Decode, Encode, Result, bail};
use std::io::Write;

macro_rules! checked_float {
    ($($vis:vis $name:ident: $value:ident in $min:literal $op:tt $max:expr => $message:literal),* $(,)?) => {$(
        $vis fn $name<'de, D: Deserializer<'de>>(d: D) -> Result<f32, D::Error> {
            let $value = ::mcrs_minecraft_core::codec::float_value(d)?;
            if $value.total_cmp(&$min).$op() && $value.total_cmp(&$max).is_le() {
                Ok($value)
            } else {
                let $value = ::mcrs_minecraft_snbt::java_float($value);
                Err(<D::Error as ::serde::de::Error>::custom(format_args!($message)))
            }
        }
    )*};
}
pub(crate) use checked_float;

checked_float! {
    pub positive_float: v in 0.0 is_gt f32::MAX => "Value must be positive: {v}",
    pub non_negative_float: v in 0.0 is_ge f32::MAX => "Value must be non-negative: {v}",
    pub unit_float: v in 0.0 is_ge 1.0 => "Value {v} outside of range [0.0:1.0]",
}

macro_rules! float_default {
    ($($default:ident / $is:ident = $value:literal),* $(,)?) => {$(
        pub fn $default() -> f32 {
            $value
        }

        pub fn $is(value: &f32) -> bool {
            value.to_bits() == $value.to_bits()
        }
    )*};
}
pub(crate) use float_default;

float_default! {
    zero / is_zero = 0.0f32,
    one / is_one = 1.0f32,
    sixteen / is_sixteen = 16.0f32,
    consume_seconds_default / is_consume_seconds_default = 1.6f32,
}

#[registry_value]
#[derive(mcrs_minecraft_registries::FromWire)]
#[dispatch(registry = mcrs_minecraft_item_component_key::consume_effect_type_keys::ConsumeEffectType, key_last)]
#[derive(Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub enum ConsumeEffect<M: Refs = Resolved> {
    ApplyEffects {
        effects: Vec<MobEffectInstance<M>>,
        #[serde(
            default = "one",
            deserialize_with = "unit_float",
            skip_serializing_if = "is_one"
        )]
        probability: f32,
    },
    RemoveEffects {
        effects: M::Set<MobEffect>,
    },
    ClearAllEffects,
    TeleportRandomly {
        #[serde(
            default = "sixteen",
            deserialize_with = "positive_float",
            skip_serializing_if = "is_sixteen"
        )]
        diameter: f32,
        #[serde(
            default = "default_true",
            deserialize_with = "nbt_flag",
            skip_serializing_if = "std::clone::Clone::clone"
        )]
        directional_particles: bool,
    },
    PlaySound {
        sound: Sound<M>,
    },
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
pub struct Consumable<M: Refs = Resolved> {
    #[serde(
        default = "consume_seconds_default",
        deserialize_with = "non_negative_float",
        skip_serializing_if = "is_consume_seconds_default"
    )]
    pub consume_seconds: f32,
    #[serde(default = "eat", skip_serializing_if = "is_eat")]
    pub animation: ItemUseAnimation,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sound: Option<Sound<M>>,
    #[serde(
        default = "default_true",
        skip_serializing_if = "std::clone::Clone::clone"
    )]
    pub has_consume_particles: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub on_consume_effects: Vec<ConsumeEffect<M>>,
}

fn eat() -> ItemUseAnimation {
    ItemUseAnimation::Eat
}

pub(crate) fn is_eat(animation: &ItemUseAnimation) -> bool {
    *animation == ItemUseAnimation::Eat
}

impl<M: Refs> Default for Consumable<M> {
    fn default() -> Self {
        Consumable {
            consume_seconds: consume_seconds_default(),
            animation: eat(),
            sound: None,
            has_consume_particles: true,
            on_consume_effects: Vec::new(),
        }
    }
}

#[registry_value]
#[derive(
    mcrs_minecraft_registries::FromWire,
    Clone,
    Debug,
    PartialEq,
    Default,
    Serialize,
    Deserialize,
    Encode,
    Decode,
)]
#[serde(deny_unknown_fields)]
pub struct DeathProtection<M: Refs = Resolved> {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub death_effects: Vec<ConsumeEffect<M>>,
}

impl Encode for ConsumeEffect<Wire> {
    fn encode(&self, mut w: impl Write) -> Result<()> {
        encode_registry_id(self.kind() as u16, &mut w)?;
        match self {
            Self::ApplyEffects {
                effects,
                probability,
            } => {
                effects.encode(&mut w)?;
                probability.encode(w)
            }
            Self::RemoveEffects { effects } => effects.encode(w),
            Self::ClearAllEffects => Ok(()),
            Self::TeleportRandomly {
                diameter,
                directional_particles,
            } => {
                diameter.encode(&mut w)?;
                directional_particles.encode(w)
            }
            Self::PlaySound { sound } => sound.encode(w),
        }
    }
}

impl Decode<'_> for ConsumeEffect<Wire> {
    fn decode(r: &mut &[u8]) -> Result<Self> {
        let id = decode_registry_id(r)?;
        let Some(kind) = ConsumeEffectType::from_protocol_id(id) else {
            bail!("unknown consume effect type {id}");
        };
        Ok(match kind {
            ConsumeEffectType::ApplyEffects => Self::ApplyEffects {
                effects: Vec::decode(r)?,
                probability: f32::decode(r)?,
            },
            ConsumeEffectType::RemoveEffects => Self::RemoveEffects {
                effects: Decode::decode(r)?,
            },
            ConsumeEffectType::ClearAllEffects => Self::ClearAllEffects,
            ConsumeEffectType::TeleportRandomly => Self::TeleportRandomly {
                diameter: f32::decode(r)?,
                directional_particles: bool::decode(r)?,
            },
            ConsumeEffectType::PlaySound => Self::PlaySound {
                sound: Decode::decode(r)?,
            },
        })
    }
}
