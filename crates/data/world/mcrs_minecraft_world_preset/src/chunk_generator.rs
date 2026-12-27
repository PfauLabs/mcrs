use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use serde::{Deserialize, Serialize};

use mcrs_minecraft_biome::source::BiomeSource;
use mcrs_minecraft_data_value::data_value;
use mcrs_minecraft_registries::{Refs, Resolved, registry_value};

#[registry_value]
#[data_value(registry = mcrs_minecraft_dimension_key::chunk_generator_keys::ChunkGeneratorType)]
#[derive(Debug, Clone, PartialEq)]
pub enum ChunkGenerator<M: Refs = Resolved> {
    Noise(NoiseChunkGenerator<M>),
    Flat(FlatChunkGenerator),
    Debug,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FlatChunkGenerator {
    pub settings: NbtTag,
}

impl FlatChunkGenerator {
    pub const SEA_LEVEL: i32 = -63;
}

#[registry_value]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NoiseChunkGenerator<M: Refs = Resolved> {
    pub biome_source: BiomeSource<M>,
    pub settings: M::Id<mcrs_minecraft_worldgen_key::registry_keys::NoiseSettings>,
}
