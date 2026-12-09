use std::collections::BTreeMap;

use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_codec::is_default;
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_resource::ResourceKeyBuf;
use serde::de::Visitor;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::component::common::compound_or_snbt;
use mcrs_minecraft_loot::registry_keys::LootTable;
use mcrs_minecraft_map_decoration::map_decoration_type_keys::MapDecorationType;
use mcrs_minecraft_recipe_key::registry_keys::Recipe;
use mcrs_minecraft_wire::{Decode, Encode, Result};
use std::io::Write;

#[derive(Clone, Debug, PartialEq, Default, Serialize, Encode, Decode)]
#[serde(transparent)]
pub struct CustomData(pub NbtCompound);

impl<'de> Deserialize<'de> for CustomData {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        compound_or_snbt(d).map(CustomData)
    }
}

#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize, Encode, Decode)]
#[serde(transparent)]
pub struct BucketEntityData(pub CustomData);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MapDecoration {
    #[serde(rename = "type")]
    pub kind: ResourceKeyBuf<MapDecorationType>,
    pub x: f64,
    pub z: f64,
    pub rotation: f32,
}

#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct MapDecorations(pub BTreeMap<String, MapDecoration>);

#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct DebugStickState(pub BTreeMap<ResourceKeyBuf<Block>, String>);

#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Recipes(pub Vec<ResourceKeyBuf<Recipe>>);

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContainerLoot {
    pub loot_table: ResourceKeyBuf<LootTable>,
    #[serde(
        default,
        deserialize_with = "seed_value",
        skip_serializing_if = "is_default"
    )]
    pub seed: i64,
}

fn seed_value<'de, D: Deserializer<'de>>(d: D) -> Result<i64, D::Error> {
    #[derive(PartialEq)]
    enum Seed {
        Json,
        Nbt,
    }

    impl Visitor<'_> for Seed {
        type Value = i64;

        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("a number")
        }

        fn visit_i64<E: serde::de::Error>(self, v: i64) -> Result<i64, E> {
            Ok(v)
        }

        fn visit_u64<E: serde::de::Error>(self, v: u64) -> Result<i64, E> {
            Ok(v.cast_signed())
        }

        fn visit_f64<E: serde::de::Error>(self, v: f64) -> Result<i64, E> {
            let truncated = v.trunc();
            Ok(
                if self == Seed::Json && (-(2f64.powi(63))..2f64.powi(64)).contains(&truncated) {
                    truncated as i128 as i64
                } else {
                    truncated as i64
                },
            )
        }
    }

    let seed = if d.is_human_readable() {
        Seed::Json
    } else {
        Seed::Nbt
    };
    d.deserialize_any(seed)
}

#[derive(Serialize)]
struct ContainerLootText<'a> {
    loot_table: &'a ResourceKeyBuf<LootTable>,
    #[serde(skip_serializing_if = "is_default")]
    seed: i64,
}

#[derive(Serialize)]
struct ContainerLootBinary<'a> {
    #[serde(skip_serializing_if = "is_default")]
    seed: i64,
    loot_table: &'a ResourceKeyBuf<LootTable>,
}

impl Serialize for ContainerLoot {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if serializer.is_human_readable() {
            ContainerLootText {
                loot_table: &self.loot_table,
                seed: self.seed,
            }
            .serialize(serializer)
        } else {
            ContainerLootBinary {
                seed: self.seed,
                loot_table: &self.loot_table,
            }
            .serialize(serializer)
        }
    }
}

macro_rules! nbt_wire {
    ($($ty:ident),* $(,)?) => {$(
        impl mcrs_minecraft_wire::Encode for $ty {
            fn encode(&self, w: impl Write) -> Result<()> {
                mcrs_minecraft_nbt_serde::encode_wire(self, w)
            }
        }

        impl mcrs_minecraft_wire::Decode<'_> for $ty {
            fn decode(r: &mut &[u8]) -> Result<Self> {
                mcrs_minecraft_nbt_serde::decode_wire(r)
            }
        }
    )*};
}

nbt_wire!(MapDecorations, DebugStickState, Recipes);
