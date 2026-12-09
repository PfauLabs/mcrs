use mcrs_minecraft_worldgen_generator::multi_noise_biomes::MultiNoiseBiomeTable;
use mcrs_minecraft_worldgen_generator::multi_noise_biomes::PresetBiomeTables;

use mcrs_minecraft_worldgen_generator::SurfaceStates;

use mcrs_minecraft_biome::overworld_preset::overworld_parameter_list;

use mcrs_minecraft_registries::Registries;

use mcrs_minecraft_worldgen_density_router::NoiseTerrain;

use mcrs_minecraft_worldgen_surface::compile::MaterialProgram;

use std::collections::HashMap;

pub fn corpus_over(ids: &HashMap<String, u16>) -> Registries {
    let mut named: Vec<(u16, &str)> = ids.iter().map(|(name, id)| (*id, name.as_str())).collect();
    named.sort_unstable();
    let names: Vec<&str> = named.into_iter().map(|(_, name)| name).collect();
    crate::support::registries_over(&names)
}

pub fn overworld_material_router(
    seed: u64,
    ids: &HashMap<String, u16>,
) -> (NoiseTerrain, MaterialProgram) {
    crate::support::material_router("overworld", seed, &corpus_over(ids))
}

pub fn overworld_biome_registry() -> (Registries, HashMap<String, u16>) {
    let texts: Vec<String> = (overworld_parameter_list().values())
        .map(ToString::to_string)
        .collect();
    let mut names: Vec<&str> = Vec::new();
    for biome in &texts {
        if !names.contains(&biome.as_str()) {
            names.push(biome);
        }
    }
    names.sort_unstable();
    let registry = crate::fill_contexts::biome_registry(&names);
    let ids = names
        .iter()
        .map(|name| {
            let id = crate::support::biome_id(&registry, name);
            ((*name).to_owned(), id.number())
        })
        .collect();
    (registry, ids)
}

pub fn fill_context(
    terrain: NoiseTerrain,
    material: MaterialProgram,
    registry: Registries,
    source: mcrs_minecraft_biome::source::BiomeSource,
) -> mcrs_minecraft_worldgen_generator::stages::FillContext {
    use mcrs_minecraft_biome::source::{BiomeSource, MultiNoiseBiomeSource};

    use crate::support::blocks;
    let surface = (
        crate::fill_contexts::surface_ids_over(&registry),
        SurfaceStates::new(&blocks().0),
    );
    let multi_noise = match &source {
        BiomeSource::MultiNoise(multi) => {
            let table = match multi {
                MultiNoiseBiomeSource::Preset(list) => {
                    let preset = crate::fill_contexts::parameter_lists()
                        .get(list.index())
                        .expect("the source names a shipped list")
                        .preset;
                    MultiNoiseBiomeTable::of_preset(preset, crate::support::biomes_of(&registry))
                        .map(std::sync::Arc::new)
                }
                MultiNoiseBiomeSource::Biomes(_) => PresetBiomeTables::default().table_of(multi),
            };
            Some(table.expect("the source resolves a table"))
        }
        _ => None,
    };
    let biomes =
        mcrs_minecraft_worldgen_generator::ColumnBiomes::new(Some(&source), multi_noise, None)
            .unwrap();
    mcrs_minecraft_worldgen_generator::stages::FillContext {
        biome: Some(std::sync::Arc::new(source)),
        program: mcrs_minecraft_worldgen_generator::stages::ColumnProgram {
            generator: mcrs_minecraft_worldgen_generator::stages::ColumnGenerator::Modern {
                surface: Some(surface),
                carver_blocks: std::sync::Arc::new(
                    mcrs_minecraft_worldgen_generator::modern_carvers::ModernCarverBlockIds::resolve(&crate::support::blocks().0, []),
                ),
            },
            biomes,
            carvers: None,
            features: None,
        },
        material: Some(std::sync::Arc::new(material)),
        ..crate::fill_contexts::bare_fill_context(terrain)
    }
}
