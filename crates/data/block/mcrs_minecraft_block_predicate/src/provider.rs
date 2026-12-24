use mcrs_minecraft_codec::{NonEmpty, PositiveFloat};
use std::fmt;
use std::marker::PhantomData;
use std::str::FromStr;

use mcrs_minecraft_core::Direction;
use mcrs_minecraft_data_value::data_value;
use mcrs_minecraft_dispatch::{Buffered, BufferedDeserializer, MapFormDeserializer};
use mcrs_minecraft_noise::proto::NoiseParam;
use mcrs_minecraft_registries::{Named, Ref, Refs, Resolved, registry_value};
use mcrs_minecraft_resource::{RegistryValue, ResourceKey, ResourceLocationBuf};
use mcrs_minecraft_value_provider::{IntProvider, Weighted};
use serde::de::Error as _;
use serde::de::{MapAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::block_state::{BlockState, StatedBlockState, of_a_known_block, serialize_stated};
use crate::predicate::BlockPredicate;
use mcrs_minecraft_block_key::block_keys::Block;

mcrs_minecraft_noise::bounded_float! {
    UnitFloat as f32 in [0.0, 1.0];
    SignedUnitFloat as f32 in [-1.0, 1.0];
}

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
        struct HolderVisitor<T> {
            human_readable: bool,
            entry: PhantomData<T>,
        }

        impl<'de, T: Deserialize<'de>> Visitor<'de> for HolderVisitor<T> {
            type Value = Holder<T>;

            fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
                formatter.write_str("a registry id or an inline entry")
            }

            fn visit_str<E: serde::de::Error>(self, id: &str) -> Result<Self::Value, E> {
                Ok(Holder::Reference(resource_location(id)?))
            }

            fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
                T::deserialize(MapFormDeserializer::new(map, self.human_readable))
                    .map(|entry| Holder::Inline(Box::new(entry)))
            }
        }

        let human_readable = deserializer.is_human_readable();
        deserializer.deserialize_any(HolderVisitor {
            human_readable,
            entry: PhantomData,
        })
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
        let human_readable = deserializer.is_human_readable();
        let value = Buffered::deserialize(deserializer)?;
        let read = |value| BufferedDeserializer::<D::Error>::new(value, human_readable);
        let state = StatedBlockState::deserialize(read(value.clone()))
            .map(BlockState::from)
            .and_then(of_a_known_block);
        let typed = <TypedBlockStateProvider<Named> as Deserialize>::deserialize(read(value));
        match (state, typed) {
            (Ok(_), Ok(_)) => Err(D::Error::custom(
                "the value is both a block state and a block state provider",
            )),
            (Ok(state), Err(_)) => Ok(Self::State(state)),
            (Err(_), Ok(provider)) => Ok(Self::Typed(provider)),
            (Err(state), Err(typed)) => Err(D::Error::custom(format_args!(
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
