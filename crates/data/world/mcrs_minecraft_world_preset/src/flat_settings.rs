use alloc::vec::Vec;

use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_codec::{Bounded, Either, OutOfRange};
use mcrs_minecraft_registries::KeySet;
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_worldgen_key::biome_keys::PLAINS;
use mcrs_minecraft_worldgen_key::registry_keys::StructureSet;
use serde::de::IgnoredAny;
use serde::{Deserialize, Deserializer, Serialize};
use tracing::error;

type Height = Bounded<0, 4064>;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FlatSettings {
    pub layers: FlatLayers,
    #[serde(default = "plains", deserialize_with = "biome")]
    pub biome: ResourceLocationBuf,
    #[serde(default)]
    pub features: bool,
    #[serde(default)]
    pub lakes: bool,
    #[serde(
        default,
        deserialize_with = "structure_overrides",
        skip_serializing_if = "Option::is_none"
    )]
    pub structure_overrides: Option<KeySet<StructureSet>>,
}

impl Default for FlatSettings {
    fn default() -> Self {
        Self {
            layers: FlatLayers::default(),
            biome: plains(),
            features: false,
            lakes: false,
            structure_overrides: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FlatLayer {
    pub block: Block,
    pub height: Height,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "Vec<FlatLayer>")]
pub struct FlatLayers(Vec<FlatLayer>);

impl FlatLayers {
    #[must_use]
    pub fn as_slice(&self) -> &[FlatLayer] {
        &self.0
    }
}

impl TryFrom<Vec<FlatLayer>> for FlatLayers {
    type Error = OutOfRange;

    fn try_from(layers: Vec<FlatLayer>) -> Result<Self, OutOfRange> {
        let mut sum = 0_i32;
        for layer in &layers {
            let height = Height::new(layer.height.0)?.0;
            sum = Height::new(sum.saturating_add(height))?.0;
        }
        Ok(Self(layers))
    }
}

fn plains() -> ResourceLocationBuf {
    PLAINS.location().to_buf()
}

fn biome<'de, D: Deserializer<'de>>(deserializer: D) -> Result<ResourceLocationBuf, D::Error> {
    Ok(read_or_log(deserializer, "biome")?.unwrap_or_else(plains))
}

fn structure_overrides<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<KeySet<StructureSet>>, D::Error> {
    read_or_log(deserializer, "structure_overrides")
}

fn read_or_log<'de, T: Deserialize<'de>, D: Deserializer<'de>>(
    deserializer: D,
    field: &str,
) -> Result<Option<T>, D::Error> {
    match Either::<T, IgnoredAny>::deserialize(deserializer)? {
        Either::Left(value) => Ok(Some(value)),
        Either::Right(_) => {
            error!(
                field,
                "a flat generator has a field that does not decode; it uses the default"
            );
            Ok(None)
        }
    }
}
