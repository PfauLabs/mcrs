use mcrs_minecraft_resource::ResourceLocationBuf;

use std::sync::Arc;

use mcrs_minecraft_biome::source::BiomeSource;

use mcrs_minecraft_registries::Registries;

use mcrs_minecraft_worldgen_feature::compile::CompiledPlacedFeature;

use mcrs_minecraft_worldgen_generator::feature_program::FeatureProgram;

use mcrs_minecraft_worldgen_generator::features::FeatureTables;

use mcrs_minecraft_worldgen_terrain::ModernCarverBlockIds;

use crate::fill_contexts::DimensionContext;
use mcrs_minecraft_worldgen_terrain::{
    ColumnGenerator, ColumnProgram, TerrainContext, dimension_y_sections,
};

use mcrs_minecraft_worldgen_seed_map::ColumnBiomes;
use mcrs_minecraft_worldgen_terrain::SurfaceStates;

use mcrs_minecraft_heightmap::heightmap_predicates;

use crate::feature_programs::build_program;
use crate::feature_programs::corpus_features;
use crate::feature_programs::one_step;
use mcrs_minecraft_registry_fixtures::block_tags;
use mcrs_minecraft_registry_fixtures::blocks;

pub const CHECKPOINT: [(&str, &str); 3] = [
    ("minecraft:plains", "minecraft:trees_plains"),
    (
        "minecraft:forest",
        "minecraft:trees_birch_and_oak_leaf_litter",
    ),
    ("minecraft:taiga", "minecraft:trees_taiga"),
];

pub fn biome_registry() -> Registries {
    let mut names: Vec<&str> = vec![
        "minecraft:badlands",
        "minecraft:eroded_badlands",
        "minecraft:frozen_ocean",
        "minecraft:deep_frozen_ocean",
    ];
    names.extend(CHECKPOINT.iter().map(|(biome, _)| *biome));
    names.push("minecraft:dappled_forest");
    names.push("minecraft:pale_garden");
    names.push("minecraft:desert");
    names.push("minecraft:beach");
    names.push("minecraft:nether_wastes");
    names.push("minecraft:jungle");
    names.push("minecraft:snowy_plains");
    names.push("minecraft:soul_sand_valley");
    names.push("minecraft:swamp");
    names.push("minecraft:end_highlands");
    names.push("minecraft:dark_forest");
    mcrs_minecraft_registry_fixtures::biome_registry(&names).unwrap()
}

pub fn tree_tables(biome: &str, placed_id: &str) -> FeatureTables {
    let id = ResourceLocationBuf::read(placed_id).unwrap();
    let entry = corpus_features()
        .placed_features
        .get(&id)
        .cloned()
        .unwrap_or_else(|| panic!("{placed_id} is not in the corpus"));
    one_step(
        vec![Arc::new(CompiledPlacedFeature {
            id: Some(id),
            placed: entry,
        })],
        biome,
    )
}

pub fn tree_dimension(biome: &str, placed_id: &str, seed: u64) -> (DimensionContext, Arc<[i32]>) {
    dimension_over(biome, Arc::new(tree_tables(biome, placed_id)), seed)
}

pub fn dimension_over(
    biome: &str,
    tables: Arc<FeatureTables>,
    seed: u64,
) -> (DimensionContext, Arc<[i32]>) {
    dimension_with(
        biome,
        |registry| build_program(&tables, corpus_features(), registry, seed as i64),
        seed,
    )
}

pub fn dimension_with(
    biome: &str,
    program: impl FnOnce(&Registries) -> FeatureProgram,
    seed: u64,
) -> (DimensionContext, Arc<[i32]>) {
    let registry = biome_registry();
    let (terrain, material) = mcrs_minecraft_worldgen_corpus_fixtures::support::material_router(
        "overworld",
        seed,
        &registry,
    )
    .unwrap();
    let terrain = Arc::new(terrain);
    let y_sections = dimension_y_sections(&terrain.router, -64, 24);
    let program = program(&registry);
    let source = Arc::new(BiomeSource::Fixed {
        biome: mcrs_minecraft_registry_fixtures::biome_id(&registry, biome).unwrap(),
    });
    let biomes = ColumnBiomes::new(Some(&source), None, None).unwrap();
    let decoration = crate::fill_contexts::feature_decoration(&terrain, Some(Arc::new(program)));
    let ctx = DimensionContext {
        terrain: TerrainContext {
            blocks: blocks().0.clone(),
            biome: Some(source),
            predicates: heightmap_predicates(blocks(), block_tags().unwrap()),
            program: ColumnProgram {
                generator: ColumnGenerator::Modern {
                    surface: Some((
                        crate::fill_contexts::surface_ids_over(&registry),
                        SurfaceStates::new(&blocks().0),
                    )),
                    carver_blocks: Arc::new(ModernCarverBlockIds::resolve(
                        &mcrs_minecraft_registry_fixtures::blocks().0,
                        [],
                    )),
                },
                biomes,
                carvers: None,
            },
            terrain: Some(terrain),
            material: Some(Arc::new(material)),
            y_sections: y_sections.clone(),
        },
        structures: None,
        decoration,
    };
    (ctx, y_sections)
}
