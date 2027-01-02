use std::sync::{Arc, OnceLock};

use mcrs_minecraft_biome::TemperatureModifier;
use mcrs_minecraft_biome::biome_climate::BiomeClimate;
use mcrs_minecraft_biome_file::BiomeFile;
use mcrs_minecraft_registries::{Registries, Registry, Tags};
use mcrs_minecraft_resource::ResourceKeyBuf;
use mcrs_minecraft_resource_id::Id;
use mcrs_minecraft_resource_id::Resolver;
use mcrs_minecraft_worldgen_key::registry_keys::Biome;

use crate::corpus_error::CorpusError;
use crate::test_registries::test_registries;

pub type Biomes = Registry<BiomeFile>;

pub fn biomes_of(registries: &Registries) -> Option<&Biomes> {
    registries.registry::<BiomeFile>()
}

pub fn biome_id(registries: &Registries, name: &str) -> Result<Id<Biome>, CorpusError> {
    let key = name
        .parse::<ResourceKeyBuf<Biome>>()
        .map_err(|_| CorpusError::BiomeName(name.to_owned()))?;
    Ok(Resolver::id(registries, &key)?)
}

pub fn corpus_biomes() -> Option<&'static Biomes> {
    biomes_of(test_registries())
}

pub fn corpus_climate() -> Option<&'static Arc<[BiomeClimate]>> {
    static CLIMATE: OnceLock<Arc<[BiomeClimate]>> = OnceLock::new();
    if let Some(climate) = CLIMATE.get() {
        return Some(climate);
    }
    let climate: Arc<[BiomeClimate]> = corpus_biomes()?
        .iter()
        .map(|(_, _, biome)| BiomeClimate {
            base_temperature: biome.temperature,
            frozen: biome.temperature_modifier == Some(TemperatureModifier::Frozen),
            has_precipitation: biome.has_precipitation,
        })
        .collect();
    Some(CLIMATE.get_or_init(|| climate))
}

pub fn biome_tags() -> Option<Tags<Biome>> {
    test_registries().tags::<Biome>()
}
