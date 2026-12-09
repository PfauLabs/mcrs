use mcrs_minecraft_worldgen_aquifer::aquifer_cells::AquiferCells;
use mcrs_minecraft_worldgen_generator::GenerationScratch;
use std::sync::Arc;

use mcrs_minecraft_biome::source::BiomeSource;
use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_registries::Diagnostics;
use mcrs_voxel::ColumnPos;

use mcrs_minecraft_worldgen_generator::flat::{FlatLayer, FlatLayers};
use mcrs_minecraft_worldgen_generator::ids::FillIds;
use mcrs_minecraft_worldgen_generator::multi_noise_biomes::PresetBiomeTables;
use mcrs_minecraft_worldgen_generator::stages::{
    ColumnGenerator, FillContext, GeneratorSetup, fill_pooled, flat_y_sections,
};
use mcrs_minecraft_worldgen_generator_fixtures::column_plans::plan_alone;
use mcrs_minecraft_worldgen_generator_fixtures::support::biome_id;
use mcrs_minecraft_worldgen_generator_fixtures::support::blocks;
use mcrs_minecraft_worldgen_generator_fixtures::support::test_registries;

#[test]
fn a_flat_dimension_fills_its_layers_with_no_router_carver_feature_or_structure() {
    let registries = test_registries();
    let mut diagnostics = Diagnostics::default();
    let fill_ids = FillIds::resolve(registries, &mut diagnostics).expect("the corpus holds ids");
    let blocks = blocks().0.clone();
    let state = |name| blocks.default_state(name).expect("a corpus block");
    let layers = FlatLayers::new(vec![
        FlatLayer {
            state: state("minecraft:bedrock"),
            height: 1,
        },
        FlatLayer {
            state: state("minecraft:dirt"),
            height: 2,
        },
    ]);
    let biome = biome_id(registries, "minecraft:plains");
    let y_sections = flat_y_sections(-64, 24);
    let ctx = FillContext::build(
        GeneratorSetup::Flat(Arc::new(layers)),
        blocks.clone(),
        y_sections.clone(),
        Some(Arc::new(BiomeSource::Fixed { biome })),
        &PresetBiomeTables::default(),
        mcrs_minecraft_heightmap::heightmap_predicates(
            mcrs_minecraft_worldgen_generator_fixtures::support::blocks(),
            mcrs_minecraft_worldgen_generator_fixtures::support::block_tags(),
        ),
        None,
        mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::surface_ids_over(registries),
        &fill_ids,
        None,
        None,
        None,
    );
    assert!(ctx.terrain.is_none());
    assert!(matches!(ctx.program.generator, ColumnGenerator::Flat(_)));
    assert!(ctx.program.carvers.is_none() && ctx.program.features.is_none());
    assert!(ctx.structures.is_none());
    assert_eq!(ctx.height_context().min_y, -64);

    let mut scratch = GenerationScratch::default();
    let mut cells = AquiferCells::default();
    let snapshot = fill_pooled(
        &ctx,
        ColumnPos::new(3, -7),
        plan_alone(&ctx, ColumnPos::new(3, -7)),
        None,
        &mut cells,
        &mut scratch,
    )
    .expect("the dimension has a noise router");
    let (palette, biomes) = snapshot.sections[0]
        .as_ref()
        .expect("the lowest section holds the layers");
    let mut states = Vec::new();
    palette.0.for_each(|state| states.push(state));
    states.sort_unstable();
    states.dedup();
    let mut wanted = [
        VoxelId::default(),
        VoxelId(state("minecraft:bedrock").number()),
        VoxelId(state("minecraft:dirt").number()),
    ];
    wanted.sort_unstable();
    assert_eq!(states, wanted);
    assert_eq!(biomes.get_cell(0, 0, 0), biomes.get_cell(15, 15, 15));
}
