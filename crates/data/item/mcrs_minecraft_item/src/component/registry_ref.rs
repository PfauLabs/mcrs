use std::borrow::Cow;
use std::fmt;

use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_block_key::registry_keys::BlockTransformer;
use mcrs_minecraft_codec::validated;
use mcrs_minecraft_codec::{Bounded, NonNegativeInt, Validate, int_value};
use mcrs_minecraft_enchantment_key::registry_keys::Enchantment;
use mcrs_minecraft_entity_data_key::registry_keys::DamageType;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_item_key::item_keys::Item;
use mcrs_minecraft_mob_effect_key::mob_effect_keys::MobEffect;
use mcrs_minecraft_registries::{
    FromWire, Named, Namer, Refs, Resolve, ResolveError, Resolved, Resolver, Wire, WireNames,
    registry_value,
};
use mcrs_minecraft_resource::{ResourceKeyBuf, ResourceLocationBuf};
use mcrs_minecraft_resource_id::Id;
use serde::de::{Error as _, IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::component::common::{is_one, one, serialize_entries};
use crate::component::consume::checked_float;
use mcrs_minecraft_registries::WireId;
use mcrs_minecraft_wire::{Decode, Encode, Result, VarInt, ensure};
use std::io::Write;

macro_rules! registry_key_component {
    ($($ty:ident($registry:ty)),* $(,)?) => {$(
        #[registry_value]
#[derive(mcrs_minecraft_registries::FromWire)]
        #[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
        #[derive(mcrs_minecraft_wire::Encode, mcrs_minecraft_wire::Decode)]
        #[serde(transparent)]
        pub struct $ty<M: Refs = Resolved>(pub M::Id<$registry>);
    )*};
}

pub(crate) use registry_key_component;

registry_key_component! {
    DamageTypeRef(DamageType),
    BlockTransformerRef(BlockTransformer),
}

macro_rules! null_as_default {
    ($($name:ident: $ty:ty = $default:expr;)*) => {$(
        fn $name<'de, D: serde::Deserializer<'de>>(d: D) -> Result<$ty, D::Error> {
            Ok(<Option<$ty> as serde::Deserialize>::deserialize(d)?.unwrap_or_else(|| $default))
        }
    )*};
}
pub(crate) use null_as_default;

pub type EnchantmentId<M> = <M as Refs>::Id<Enchantment>;

#[derive(Clone, Debug)]
pub struct Enchantments<M: Refs = Resolved>(pub Vec<(EnchantmentId<M>, i32)>);

impl<M: Refs> Default for Enchantments<M> {
    fn default() -> Self {
        Enchantments(Vec::new())
    }
}

impl Enchantments {
    pub fn level(&self, enchantment: Id<Enchantment>) -> i32 {
        self.0
            .iter()
            .find(|(id, _)| *id == enchantment)
            .map_or(0, |(_, level)| *level)
    }
}

impl Resolve for Enchantments {
    type Named = Enchantments<Named>;

    fn resolve<C: Resolver>(named: Enchantments<Named>, ctx: &C) -> Result<Self, ResolveError> {
        named
            .0
            .into_iter()
            .map(|(key, level)| {
                Ok((
                    Id::resolve(key.clone(), ctx).map_err(|e| e.at(key.location()))?,
                    level,
                ))
            })
            .collect::<Result<_, _>>()
            .map(Enchantments)
    }

    fn name<C: Namer>(&self, names: &C) -> Result<Enchantments<Named>, ResolveError> {
        self.0
            .iter()
            .map(|(id, level)| Ok((id.name(names)?, *level)))
            .collect::<Result<_, _>>()
            .map(Enchantments)
    }
}

impl FromWire for Enchantments {
    type Wire = Enchantments<Wire>;

    fn from_wire<C: WireNames>(wire: Enchantments<Wire>, ctx: &C) -> Result<Self, ResolveError> {
        wire.0
            .into_iter()
            .enumerate()
            .map(|(at, (id, level))| {
                Ok((Id::from_wire(id, ctx).map_err(|e| e.at_index(at))?, level))
            })
            .collect::<Result<_, _>>()
            .map(Enchantments)
    }

    fn to_wire<C: WireNames>(&self, ctx: &C) -> Result<Enchantments<Wire>, ResolveError> {
        self.0
            .iter()
            .map(|(id, level)| Ok((id.to_wire(ctx)?, *level)))
            .collect::<Result<_, _>>()
            .map(Enchantments)
    }
}

impl<M: Refs> PartialEq for Enchantments<M> {
    fn eq(&self, other: &Self) -> bool {
        self.0.len() == other.0.len() && self.0.iter().all(|entry| other.0.contains(entry))
    }
}

pub const MIN_ENCHANTMENT_LEVEL: i32 = 1;
pub const MAX_ENCHANTMENT_LEVEL: i32 = 255;

fn check_level(level: i32) -> Result<i32, String> {
    if (MIN_ENCHANTMENT_LEVEL..=MAX_ENCHANTMENT_LEVEL).contains(&level) {
        Ok(level)
    } else {
        Err(format!(
            "Value {level} outside of range [{MIN_ENCHANTMENT_LEVEL}:{MAX_ENCHANTMENT_LEVEL}]"
        ))
    }
}

impl Serialize for Enchantments<Named> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        serialize_entries(&self.0, s)
    }
}

impl<'de> Deserialize<'de> for Enchantments<Named> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct Level(i32);

        impl<'de> Deserialize<'de> for Level {
            fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                check_level(int_value(d)?)
                    .map(Level)
                    .map_err(D::Error::custom)
            }
        }

        struct EnchantmentsVisitor;

        impl<'de> Visitor<'de> for EnchantmentsVisitor {
            type Value = Enchantments<Named>;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a map of enchantment ids to levels")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut entries: Vec<(Cow<'de, str>, EnchantmentId<Named>, i32)> =
                    Vec::with_capacity(map.size_hint().unwrap_or(0));
                while let Some((raw, Level(level))) = map.next_entry::<Cow<'de, str>, Level>()? {
                    if let Some(entry) = entries.iter_mut().find(|(r, _, _)| *r == raw) {
                        entry.2 = level;
                        continue;
                    }
                    let key = ResourceKeyBuf::from_location(
                        ResourceLocationBuf::read(&raw).map_err(A::Error::custom)?,
                    );
                    if entries.iter().any(|(_, k, _)| *k == key) {
                        return Err(A::Error::custom(format_args!(
                            "Duplicate entry for key: {}",
                            key.location()
                        )));
                    }
                    entries.push((raw, key, level));
                }
                Ok(Enchantments(
                    entries
                        .into_iter()
                        .map(|(_, k, level)| (k, level))
                        .collect(),
                ))
            }
        }

        d.deserialize_map(EnchantmentsVisitor)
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
#[serde(transparent)]
pub struct StoredEnchantments<M: Refs = Resolved>(pub Enchantments<M>);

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
pub struct DamageResistant<M: Refs = Resolved> {
    pub types: M::Set<DamageType>,
}

#[registry_value]
#[derive(mcrs_minecraft_registries::FromWire, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tool<M: Refs = Resolved> {
    pub rules: Vec<ToolRule<M>>,
    #[serde(
        default = "default_mining_speed",
        deserialize_with = "mining_speed_or_default",
        skip_serializing_if = "is_default_mining_speed"
    )]
    pub default_mining_speed: f32,
    #[serde(
        default = "one",
        deserialize_with = "damage_per_block_or_default",
        skip_serializing_if = "is_one"
    )]
    pub damage_per_block: NonNegativeInt,
    #[serde(
        default = "mcrs_minecraft_codec::default_true",
        deserialize_with = "creative_or_default",
        skip_serializing_if = "mcrs_minecraft_codec::is_true"
    )]
    pub can_destroy_blocks_in_creative: bool,
}

null_as_default! {
    mining_speed_or_default: f32 = default_mining_speed();
    damage_per_block_or_default: NonNegativeInt = one();
    creative_or_default: bool = true;
}

fn default_mining_speed() -> f32 {
    1.0
}

pub(crate) fn is_default_mining_speed(speed: &f32) -> bool {
    speed.to_bits() == 1.0f32.to_bits()
}

impl<M: Refs> Default for Tool<M> {
    fn default() -> Self {
        Tool {
            rules: Vec::new(),
            default_mining_speed: 1.0,
            damage_per_block: one(),
            can_destroy_blocks_in_creative: true,
        }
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
#[serde(deny_unknown_fields, remote = "Self")]
pub struct ToolRule<M: Refs = Resolved> {
    pub blocks: M::Set<Block>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speed: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub correct_for_drops: Option<bool>,
}

validated!(ToolRule<Named>);

impl<M: Refs> Validate for ToolRule<M> {
    fn validate(&self) -> Result<(), String> {
        match self.speed {
            Some(speed) if !(speed > 0.0 && speed <= f32::MAX) => {
                Err(format!("Value must be positive: {speed:?}"))
            }
            _ => Ok(()),
        }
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
pub struct Repairable<M: Refs = Resolved> {
    pub items: M::Set<Item>,
}

pub const MAX_MOB_VISIBILITY: f32 = 10.0;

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
pub struct MobVisibility<M: Refs = Resolved> {
    pub targeting_entity_types: M::Set<EntityType>,
    #[serde(deserialize_with = "visibility")]
    pub visibility: f32,
}

checked_float! {
    visibility: v in 0.0 is_ge MAX_MOB_VISIBILITY => "Value must be within range [0.0;10.0]: {v}",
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
#[serde(transparent)]
pub struct ProvidesBannerPatterns<M: Refs = Resolved>(
    pub M::Set<mcrs_minecraft_banner_pattern::registry_keys::BannerPattern>,
);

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
#[serde(transparent)]
pub struct SuspiciousStewEffects<M: Refs = Resolved>(pub Vec<StewEntry<M>>);

pub const DEFAULT_STEW_DURATION: i32 = 160;

#[registry_value]
#[derive(mcrs_minecraft_registries::FromWire, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StewEntry<M: Refs = Resolved> {
    pub id: M::Id<MobEffect>,
    #[serde(
        default = "default_stew_duration",
        deserialize_with = "lenient_duration",
        skip_serializing_if = "is_default_stew_duration"
    )]
    pub duration: i32,
}

fn default_stew_duration() -> i32 {
    DEFAULT_STEW_DURATION
}

fn is_default_stew_duration(duration: &i32) -> bool {
    *duration == DEFAULT_STEW_DURATION
}

fn lenient_duration<'de, D: Deserializer<'de>>(d: D) -> Result<i32, D::Error> {
    struct LenientDuration {
        human_readable: bool,
    }

    impl<'de> Visitor<'de> for LenientDuration {
        type Value = i32;

        fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
            f.write_str("a duration")
        }

        fn visit_i64<E: serde::de::Error>(self, v: i64) -> Result<i32, E> {
            Ok(v as i32)
        }

        fn visit_u64<E: serde::de::Error>(self, v: u64) -> Result<i32, E> {
            Ok(v as i32)
        }

        fn visit_f64<E: serde::de::Error>(self, v: f64) -> Result<i32, E> {
            if self.human_readable {
                int_value(serde::de::value::F64Deserializer::<E>::new(v))
            } else {
                Ok(v as i32)
            }
        }

        fn visit_bool<E: serde::de::Error>(self, _: bool) -> Result<i32, E> {
            Ok(DEFAULT_STEW_DURATION)
        }

        fn visit_unit<E: serde::de::Error>(self) -> Result<i32, E> {
            Ok(DEFAULT_STEW_DURATION)
        }

        fn visit_str<E: serde::de::Error>(self, _: &str) -> Result<i32, E> {
            Ok(DEFAULT_STEW_DURATION)
        }

        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<i32, A::Error> {
            while seq.next_element::<IgnoredAny>()?.is_some() {}
            Ok(DEFAULT_STEW_DURATION)
        }

        fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<i32, A::Error> {
            while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
            Ok(DEFAULT_STEW_DURATION)
        }
    }

    let human_readable = d.is_human_readable();
    d.deserialize_any(LenientDuration { human_readable })
}

impl Encode for Enchantments<Wire> {
    fn encode(&self, mut w: impl Write) -> Result<()> {
        VarInt(self.0.len() as i32).encode(&mut w)?;
        for (enchantment, level) in &self.0 {
            enchantment.encode(&mut w)?;
            VarInt(*level).encode(&mut w)?;
        }
        Ok(())
    }
}

impl Decode<'_> for Enchantments<Wire> {
    fn decode(r: &mut &[u8]) -> Result<Self> {
        let len = VarInt::decode(r)?.0;
        ensure!(len >= 0, "attempt to decode a map with negative length");
        let mut entries: Vec<(WireId<Enchantment>, i32)> =
            Vec::with_capacity((len as usize).min(r.len()));
        let mut at: std::collections::HashMap<_, usize> =
            std::collections::HashMap::with_capacity(entries.capacity());
        for _ in 0..len {
            let enchantment = WireId::decode(r)?;
            let level = VarInt::decode(r)?.0;
            ensure!(
                (0..=MAX_ENCHANTMENT_LEVEL).contains(&level),
                "Enchantment {enchantment:?} has invalid level {level}"
            );
            if let Some(entry) = at
                .get(&enchantment)
                .and_then(|&index| entries.get_mut(index))
            {
                entry.1 = level;
            } else {
                at.insert(enchantment, entries.len());
                entries.push((enchantment, level));
            }
        }
        Ok(Enchantments(entries))
    }
}

impl Encode for Tool<Wire> {
    fn encode(&self, mut w: impl Write) -> Result<()> {
        self.rules.encode(&mut w)?;
        self.default_mining_speed.encode(&mut w)?;
        VarInt(self.damage_per_block.0).encode(&mut w)?;
        self.can_destroy_blocks_in_creative.encode(w)
    }
}

impl Decode<'_> for Tool<Wire> {
    fn decode(r: &mut &[u8]) -> Result<Self> {
        Ok(Tool {
            rules: Vec::decode(r)?,
            default_mining_speed: f32::decode(r)?,
            damage_per_block: Bounded(VarInt::decode(r)?.0),
            can_destroy_blocks_in_creative: bool::decode(r)?,
        })
    }
}

impl Encode for StewEntry<Wire> {
    fn encode(&self, mut w: impl Write) -> Result<()> {
        self.id.encode(&mut w)?;
        VarInt(self.duration).encode(w)
    }
}

impl Decode<'_> for StewEntry<Wire> {
    fn decode(r: &mut &[u8]) -> Result<Self> {
        Ok(StewEntry {
            id: Decode::decode(r)?,
            duration: VarInt::decode(r)?.0,
        })
    }
}
