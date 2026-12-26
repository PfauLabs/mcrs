use mcrs_minecraft_codec::{NonEmpty, PositiveFloat};
use std::str::FromStr;

use mcrs_minecraft_core::Direction;
use mcrs_minecraft_data_value::{DataKind, Held, ReadHeld, data_value, read_held};
use mcrs_minecraft_noise::proto::NoiseParam;
use mcrs_minecraft_registries::{Named, Ref, Refs, Resolved, registry_value};
use mcrs_minecraft_resource::{RegistryValue, ResourceKey, ResourceLocationBuf};
use mcrs_minecraft_value_provider::{IntProvider, Weighted};
use serde::de::{Error as _, SeqAccess};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::block_state::{BlockState, StatedBlockState, of_a_known_block, serialize_stated};
use crate::predicate::BlockPredicate;
use mcrs_minecraft_block_key::block_keys::Block;

mcrs_minecraft_noise::bounded_float! {
    UnitFloat as f32 in [0.0, 1.0];
    SignedUnitFloat as f32 in [-1.0, 1.0];
}

#[data_value]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(untagged)]
pub enum IntRange {
    Point(i32),
    Pair([i32; 2]),
    Named {
        min_inclusive: i32,
        max_inclusive: i32,
    },
}

impl IntRange {
    pub fn min_inclusive(self) -> i32 {
        match self {
            IntRange::Point(value) => value,
            IntRange::Pair([min, _]) => min,
            IntRange::Named { min_inclusive, .. } => min_inclusive,
        }
    }

    pub fn max_inclusive(self) -> i32 {
        match self {
            IntRange::Point(value) => value,
            IntRange::Pair([_, max]) => max,
            IntRange::Named { max_inclusive, .. } => max_inclusive,
        }
    }
}

fn variety_range<'de, D: Deserializer<'de>>(deserializer: D) -> Result<IntRange, D::Error> {
    let range = IntRange::deserialize(deserializer)?;
    if range.min_inclusive() < 1 {
        return Err(D::Error::custom(format!(
            "Range limit too low, expected at least 1 [{}-{}]",
            range.min_inclusive(),
            range.max_inclusive()
        )));
    }
    if range.max_inclusive() > 64 {
        return Err(D::Error::custom(format!(
            "Range limit too high, expected at most 64 [{}-{}]",
            range.min_inclusive(),
            range.max_inclusive()
        )));
    }
    Ok(range)
}

#[derive(Debug, Clone, PartialEq)]
pub enum Holder<T> {
    Reference(ResourceLocationBuf),
    Inline(Box<T>),
}

impl<V: RegistryValue> From<ResourceKey<'static, V::Registry>> for Holder<V> {
    fn from(key: ResourceKey<'static, V::Registry>) -> Self {
        Holder::Reference(key.location().into())
    }
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Holder<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        read_held(deserializer)
    }
}

impl<'de, T: Deserialize<'de>> ReadHeld<'de> for Holder<T> {
    fn read_held<A: SeqAccess<'de>>(mut held: Held<A>) -> Result<Self, A::Error> {
        match held.kind() {
            DataKind::String => resource_location(&held.read::<String>()?).map(Holder::Reference),
            DataKind::Map => held.read().map(Holder::Inline),
            _ => Err(A::Error::custom(
                "expected a registry id or an inline entry",
            )),
        }
    }
}

impl<T: Serialize> Serialize for Holder<T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Holder::Reference(id) => id.serialize(serializer),
            Holder::Inline(entry) => entry.serialize(serializer),
        }
    }
}

pub type BlockStateProvider<M = Resolved> = Ref<
    M,
    mcrs_minecraft_block_key::registry_keys::DirectBlockStateProvider,
    DirectBlockStateProvider<M>,
>;

#[registry_value]
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(untagged)]
pub enum DirectBlockStateProvider<M: Refs = Resolved> {
    State(#[serde(serialize_with = "serialize_stated")] BlockState),
    Typed(TypedBlockStateProvider<M>),
}

impl<'de> Deserialize<'de> for DirectBlockStateProvider<Named> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        read_held(deserializer)
    }
}

impl<'de> ReadHeld<'de> for DirectBlockStateProvider<Named> {
    fn read_held<A: SeqAccess<'de>>(mut held: Held<A>) -> Result<Self, A::Error> {
        let state = held
            .read::<StatedBlockState>()
            .map(BlockState::from)
            .and_then(of_a_known_block);
        let typed = held.read::<TypedBlockStateProvider<Named>>();
        match (state, typed) {
            (Ok(_), Ok(_)) => Err(A::Error::custom(
                "the value is both a block state and a block state provider",
            )),
            (Ok(state), Err(_)) => Ok(Self::State(state)),
            (Err(_), Ok(provider)) => Ok(Self::Typed(provider)),
            (Err(state), Err(typed)) => Err(A::Error::custom(format_args!(
                "not a block state: {state}; not a block state provider: {typed}"
            ))),
        }
    }
}

impl RegistryValue for DirectBlockStateProvider {
    type Registry = mcrs_minecraft_block_key::registry_keys::DirectBlockStateProvider;
}

#[registry_value]
#[data_value(registry = mcrs_minecraft_block_key::block_state_provider_type_keys::BlockStateProviderType)]
#[derive(Debug, Clone, PartialEq)]
pub enum TypedBlockStateProvider<M: Refs = Resolved> {
    Simple {
        state: BlockState,
    },
    Weighted {
        entries: NonEmpty<Weighted<BlockState>>,
    },
    RuleBased {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fallback: Option<BlockStateProvider<M>>,
        rules: Vec<StateRule<M>>,
    },
    RandomizedInt {
        source: BlockStateProvider<M>,
        property: String,
        values: IntProvider,
    },
    Rotated {
        state: BlockStateProvider<M>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        direction: Option<Direction>,
    },
    RandomBlock {
        blocks: M::Set<Block>,
    },
    CopyProperties {
        source: BlockStateProvider<M>,
    },
    Noise {
        seed: i64,
        noise: NoiseParam,
        scale: PositiveFloat,
        states: NonEmpty<BlockState>,
    },
    NoiseThreshold {
        seed: i64,
        noise: NoiseParam,
        scale: PositiveFloat,
        threshold: SignedUnitFloat,
        high_chance: UnitFloat,
        default_state: BlockState,
        low_states: NonEmpty<BlockState>,
        high_states: NonEmpty<BlockState>,
    },
    DualNoise {
        #[serde(deserialize_with = "variety_range")]
        variety: IntRange,
        slow_noise: NoiseParam,
        slow_scale: PositiveFloat,
        seed: i64,
        noise: NoiseParam,
        scale: PositiveFloat,
        states: NonEmpty<BlockState>,
    },
}

#[registry_value]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StateRule<M: Refs = Resolved> {
    pub if_true: BlockPredicate<M>,
    pub then: BlockStateProvider<M>,
}

fn resource_location<E: serde::de::Error>(id: &str) -> Result<ResourceLocationBuf, E> {
    ResourceLocationBuf::from_str(id).map_err(|_| E::custom(format!("Not a valid id: {id}")))
}
