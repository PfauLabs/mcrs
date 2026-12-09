use mcrs_minecraft_biome::source::{BiomeSource, build_beta_lookup_table};

use mcrs_minecraft_registries::Registries;

use std::sync::Arc;

pub fn build_beta_biome_source() -> (BiomeSource, Registries) {
    let land: Vec<String> = (0..11)
        .map(|i| format!("minecraft:land_biome_{i}"))
        .collect();
    let surface = [
        "minecraft:eroded_badlands",
        "minecraft:frozen_ocean",
        "minecraft:deep_frozen_ocean",
    ];
    let names: Vec<&str> = land.iter().map(String::as_str).chain(surface).collect();
    let registry = crate::fill_contexts::biome_registry(&names);
    let land_biomes = std::array::from_fn(|i| crate::support::biome_id(&registry, &land[i]));
    let biome_source = BiomeSource::Beta {
        land_biomes,
        lookup: Arc::new(build_beta_lookup_table()),
    };
    (biome_source, registry)
}
