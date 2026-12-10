use mcrs_minecraft_biome::source::{BiomeSource, build_beta_lookup_table};

use mcrs_minecraft_registries::Registries;

use std::sync::Arc;

pub fn build_beta_biome_source() -> anyhow::Result<(BiomeSource, Registries)> {
    let land: Vec<String> = (0..11)
        .map(|i| format!("minecraft:land_biome_{i}"))
        .collect();
    let surface = [
        "minecraft:eroded_badlands",
        "minecraft:frozen_ocean",
        "minecraft:deep_frozen_ocean",
    ];
    let names: Vec<&str> = land.iter().map(String::as_str).chain(surface).collect();
    let registry = mcrs_minecraft_registry_fixtures::biome_registry(&names)?;
    let land_biomes: anyhow::Result<Vec<_>> = land
        .iter()
        .map(|name| mcrs_minecraft_registry_fixtures::biome_id(&registry, name))
        .collect();
    let land_biomes = land_biomes?
        .try_into()
        .map_err(|_| anyhow::anyhow!("eleven land biomes"))?;
    let biome_source = BiomeSource::Beta {
        land_biomes,
        lookup: Arc::new(build_beta_lookup_table()),
    };
    Ok((biome_source, registry))
}
