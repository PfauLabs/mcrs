use alloc::format;
use alloc::string::ToString;

use mcrs_minecraft_nbt::Error;
use mcrs_minecraft_nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_nbt_serde::to_nbt_compound;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use mcrs_minecraft_biome::source::BiomeSource;
use mcrs_minecraft_data_value::{DataValue, OpenEntry, data_value};
use mcrs_minecraft_registries::{Named, Refs, Resolved, registry_value};
use mcrs_minecraft_resource::ResourceLocation;

pub trait GeneratorSettings: Serialize + DeserializeOwned {
    const TYPE: ResourceLocation<'static>;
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

impl ChunkGenerator {
    pub fn fields(&self) -> Result<DataValue, Error> {
        let fields = match self {
            Self::Noise(_) => return Err(needs_registries(self.location())),
            Self::Flat(flat) => to_nbt_compound(flat)?,
            Self::Debug => NbtCompound::new(),
            Self::Plugin(entry) => return Ok(entry.fields.clone()),
        };
        Ok(DataValue::from(NbtTag::Compound(fields)))
    }

    pub fn from_fields(id: ResourceLocation<'_>, mut fields: DataValue) -> Result<Self, Error> {
        fields.insert("type", &id.to_string());
        match fields.read::<ChunkGenerator<Named>, Error>()? {
            ChunkGenerator::Noise(_) => Err(needs_registries(&id.to_string())),
            ChunkGenerator::Flat(flat) => Ok(Self::Flat(flat)),
            ChunkGenerator::Debug => Ok(Self::Debug),
            ChunkGenerator::Plugin(entry) => Ok(Self::Plugin(entry)),
        }
    }
}

fn needs_registries(id: &str) -> Error {
    Error::SerdeError(format!("a generator of the type {id} needs the registries"))
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FlatChunkGenerator {
    pub settings: NbtTag,
}

#[registry_value]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NoiseChunkGenerator<M: Refs = Resolved> {
    pub biome_source: BiomeSource<M>,
    pub settings: M::Id<mcrs_minecraft_worldgen_key::registry_keys::NoiseSettings>,
}
