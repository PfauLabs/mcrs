use mcrs_minecraft_codec::{Bounded, Either};
use mcrs_minecraft_registries::KeySet;
use mcrs_minecraft_resource::{ResourceLocation, ResourceLocationBuf, rl};
use mcrs_minecraft_worldgen_key::registry_keys::StructureSet;
use serde::de::IgnoredAny;
use serde::{Deserialize, Deserializer, Serialize};

pub(crate) const MAX_HEIGHT: i32 = 4064;
pub(crate) const FALLBACK_BIOME: ResourceLocation<'static> = rl!("minecraft:plains");

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FlatSettingsFile {
    pub layers: Vec<FlatLayerFile>,
    #[serde(default = "fallback_biome", deserialize_with = "biome")]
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

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FlatLayerFile {
    pub block: ResourceLocationBuf,
    pub height: Bounded<0, MAX_HEIGHT>,
}

fn fallback_biome() -> ResourceLocationBuf {
    FALLBACK_BIOME.to_buf()
}

fn biome<'de, D: Deserializer<'de>>(deserializer: D) -> Result<ResourceLocationBuf, D::Error> {
    Ok(match Either::<_, IgnoredAny>::deserialize(deserializer)? {
        Either::Left(biome) => biome,
        Either::Right(_) => fallback_biome(),
    })
}

fn structure_overrides<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<KeySet<StructureSet>>, D::Error> {
    Ok(match Either::<_, IgnoredAny>::deserialize(deserializer)? {
        Either::Left(sets) => Some(sets),
        Either::Right(_) => None,
    })
}
