use std::sync::Arc;

use mcrs_minecraft_biome::source::BiomeSource;
use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_heightmap::heightmap_predicates;
use mcrs_voxel::ColumnPos;

use mcrs_minecraft_registry_fixtures::block_tags;
use mcrs_minecraft_registry_fixtures::blocks;
use mcrs_minecraft_worldgen_generator::generate_area;
use mcrs_minecraft_worldgen_generator_fixtures::feature_programs::build_program;
use mcrs_minecraft_worldgen_generator_fixtures::feature_programs::corpus_features;
use mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::DimensionContext;
use mcrs_minecraft_worldgen_generator_fixtures::trees::tree_tables;
use mcrs_minecraft_worldgen_seed_map::ColumnBiomes;
use mcrs_minecraft_worldgen_seed_map::EndBiomes;
use mcrs_minecraft_worldgen_terrain::ModernCarverBlockIds;
use mcrs_minecraft_worldgen_terrain::SurfaceStates;
use mcrs_minecraft_worldgen_terrain::{
    ColumnGenerator, ColumnProgram, TerrainContext, dimension_y_sections,
};

#[test]
fn the_end_spikes_stand_around_the_origin() {
    let seed = 7;
    let registry = mcrs_minecraft_registry_fixtures::biome_registry(&[
        "minecraft:badlands",
        "minecraft:eroded_badlands",
        "minecraft:frozen_ocean",
        "minecraft:deep_frozen_ocean",
        "minecraft:the_end",
        "minecraft:end_highlands",
        "minecraft:end_midlands",
        "minecraft:small_end_islands",
        "minecraft:end_barrens",
    ])
    .unwrap();
    let end = EndBiomes::from_lookup(|key| {
        mcrs_minecraft_registries::Resolver::id(&registry, &key.into()).ok()
    })
    .expect("the registry holds the end biomes");
    let (terrain, material) =
        mcrs_minecraft_worldgen_corpus_fixtures::support::material_router("end", seed, &registry)
            .unwrap();
    let terrain = Arc::new(terrain);
    let y_sections = dimension_y_sections(&terrain.router, 0, 16);
    let tables = tree_tables("minecraft:the_end", "minecraft:end_spike");
    let program = build_program(&tables, corpus_features(), &registry, seed as i64);
    let source = BiomeSource::TheEnd;
    let decoration = mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::feature_decoration(
        &terrain,
        Some(Arc::new(program)),
    );
    let ctx = DimensionContext {
        terrain: TerrainContext {
            blocks: blocks().0.clone(),
            biome: Some(Arc::new(source.clone())),
            predicates: heightmap_predicates(blocks(), block_tags().unwrap()),
            program: ColumnProgram {
                generator: ColumnGenerator::Modern {
                    surface: Some((
                        mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::surface_ids_over(
                            &registry,
                        ),
                        SurfaceStates::new(&blocks().0),
                    )),
                    carver_blocks: ModernCarverBlockIds::resolve(
                        mcrs_minecraft_registry_fixtures::corpus(),
                        [],
                    ),
                },
                biomes: ColumnBiomes::new(Some(&source), None, Some(end)).unwrap(),
                carvers: None,
            },
            terrain: Some(terrain),
            material: Some(Arc::new(material)),
            y_sections,
        },
        structures: None,
        decoration,
    };
    let obsidian = VoxelId::from(
        blocks()
            .0
            .default_state("minecraft:obsidian")
            .unwrap()
            .number(),
    );

    let region = generate_area(
        &ctx.terrain,
        ctx.structures.as_deref(),
        &ctx.decoration,
        ColumnPos::new(-3, -3),
        ColumnPos::new(2, 2),
    )
    .expect("the area generates");

    let holds_obsidian = region.values().any(|column| {
        column.sections.iter().flatten().any(|(palette, _)| {
            let mut found = false;
            palette.for_each_distinct(|state| found |= state == obsidian);
            found
        })
    });
    assert!(
        holds_obsidian,
        "the spikes of the end stand within 48 blocks of the origin"
    );
}
