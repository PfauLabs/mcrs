use alloc::format;

use mcrs_minecraft_nbt::Error;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_nbt_serde::to_nbt_compound;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use mcrs_minecraft_biome::source::BiomeSource;
use mcrs_minecraft_data_value::{DataValue, OpenEntry, data_value};
use mcrs_minecraft_registries::{Refs, Resolved, registry_value};
use mcrs_minecraft_resource::{DEFAULT_NAMESPACE, ResourceLocation};

use crate::flat_settings::FlatSettings;

pub const DEFAULT_SEA_LEVEL: i32 = 63;

pub trait GeneratorSettings: Serialize + DeserializeOwned {
    const TYPE: ResourceLocation<'static>;

    fn into_chunk_generator(self) -> Result<ChunkGenerator, Error> {
        if Self::TYPE.namespace() == DEFAULT_NAMESPACE {
            return Err(Error::SerdeError(format!(
                "{} is not the type of a plugin generator",
                Self::TYPE
            )));
        }
        Ok(ChunkGenerator::Plugin(OpenEntry {
            id: Self::TYPE.to_buf(),
            fields: DataValue::from(NbtTag::Compound(to_nbt_compound(&self)?)),
        }))
    }

    fn from_chunk_generator(generator: &ChunkGenerator) -> Result<Self, Error> {
        match generator {
            ChunkGenerator::Plugin(entry) if entry.id == Self::TYPE => entry.fields.as_ref().read(),
            _ => Err(Error::SerdeError(format!(
                "the settings of {} are not those of {}",
                generator.location(),
                Self::TYPE
            ))),
        }
    }
}

#[registry_value]
#[data_value(
    registry = mcrs_minecraft_dimension_key::chunk_generator_keys::ChunkGeneratorType,
    open = Plugin
)]
#[derive(Debug, Clone, PartialEq)]
pub enum ChunkGenerator<M: Refs = Resolved> {
    Noise(NoiseChunkGenerator<M>),
    Flat(FlatChunkGenerator),
    Debug,
    Plugin(OpenEntry),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FlatChunkGenerator {
    pub settings: FlatSettings,
}

#[registry_value]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NoiseChunkGenerator<M: Refs = Resolved> {
    pub biome_source: BiomeSource<M>,
    pub settings: M::Id<mcrs_minecraft_worldgen_key::registry_keys::NoiseSettings>,
}
