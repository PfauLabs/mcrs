use mcrs_minecraft_registry_fixtures::biome_registry;
use mcrs_minecraft_registry_fixtures::block_tags;
use mcrs_minecraft_registry_fixtures::blocks;
use mcrs_minecraft_registry_fixtures::test_registries;
use mcrs_minecraft_resource::{ResourceKeyBuf, ResourceLocationBuf};
use mcrs_minecraft_volume::ColumnLayout;
use std::sync::{Arc, LazyLock};

use mcrs_minecraft_block_support::BlockSupport;
use mcrs_minecraft_chunk::voxel_palette::{BiomePalette, BlockPalette};
use mcrs_minecraft_chunk::{ColumnHeights, VoxelId};
use mcrs_minecraft_registries::Registries;
use mcrs_minecraft_worldgen_generator::stages::{
    DimensionWorldgen, FeatureDecoration, FeaturePlan,
};
use mcrs_voxel::ColumnPos;

use mcrs_minecraft_worldgen_staging::{
    FilledSnapshot, RegionSnapshots, TerrainHeightmaps, region_column,
};

pub fn surface_ids_over(registries: &Registries) -> mcrs_minecraft_worldgen_terrain::SurfaceIds {
    let mut diagnostics = mcrs_minecraft_registries::Diagnostics::default();
    mcrs_minecraft_worldgen_terrain::SurfaceIds::resolve(registries, &mut diagnostics)
        .unwrap_or_else(|| panic!("the registries hold the surface biomes: {diagnostics}"))
}

pub fn dimension_worldgen(
    terrain: mcrs_minecraft_worldgen_terrain::TerrainContext,
    decoration: FeatureDecoration,
) -> DimensionWorldgen {
    let structures = mcrs_minecraft_worldgen_seed_map::StructureIndex::new(
        Arc::clone(&decoration.structures),
        Arc::clone(&terrain.terrain),
        terrain.program.biomes.clone(),
        terrain.predicates.clone(),
        Arc::clone(&decoration.features.world),
        Arc::from([]),
        terrain.layout,
    )
    .unwrap_or_else(|error| panic!("the fixture tables place no set at the origin: {error}"));
    DimensionWorldgen {
        terrain,
        structures: Arc::new(structures),
        decoration,
    }
}

pub fn with_program(
    worldgen: &DimensionWorldgen,
    program: Arc<mcrs_minecraft_worldgen_generator::feature_program::FeatureProgram>,
) -> FeatureDecoration {
    FeatureDecoration {
        features: FeaturePlan {
            program,
            world: Arc::clone(world_states()),
        },
        ..worldgen.decoration.clone()
    }
}

pub fn feature_decoration(
    terrain: &mcrs_minecraft_worldgen_density_router::NoiseTerrain,
    features: Option<Arc<mcrs_minecraft_worldgen_generator::feature_program::FeatureProgram>>,
) -> FeatureDecoration {
    FeatureDecoration {
        features: FeaturePlan {
            program: features.unwrap_or_else(empty_program),
            world: Arc::clone(world_states()),
        },
        structures: Arc::new(
            mcrs_minecraft_worldgen_structure::frozen::DimensionStructureTables {
                frozen: Arc::default(),
                live: Vec::new(),
            },
        ),
        seed: terrain.router.world_seed,
        support: block_support().clone(),
    }
}

fn block_support() -> &'static BlockSupport {
    static SUPPORT: LazyLock<BlockSupport> = LazyLock::new(|| {
        let (support, issues) = BlockSupport::bake(&blocks().0, test_registries());
        if let Some(issue) = issues.first() {
            panic!("the block support of the test registries bakes with an issue: {issue}");
        }
        support
    });
    &SUPPORT
}

pub fn bare_fill_context(
    terrain: impl Into<std::sync::Arc<mcrs_minecraft_worldgen_density_router::NoiseTerrain>>,
) -> DimensionWorldgen {
    fill_context_with(terrain, None)
}

pub fn fill_context_with(
    terrain: impl Into<std::sync::Arc<mcrs_minecraft_worldgen_density_router::NoiseTerrain>>,
    features: Option<
        std::sync::Arc<mcrs_minecraft_worldgen_generator::feature_program::FeatureProgram>,
    >,
) -> DimensionWorldgen {
    let terrain = terrain.into();
    let decoration = feature_decoration(&terrain, features);
    dimension_worldgen(
        mcrs_minecraft_worldgen_terrain::TerrainContext {
            layout: mcrs_minecraft_worldgen_terrain::dimension_layout(&terrain.router, -64, 24)
                .expect("a column extent"),
            terrain,
            material: None,
            blocks: blocks().0.clone(),
            predicates: mcrs_minecraft_heightmap::heightmap_predicates(
                blocks(),
                block_tags().unwrap(),
            ),
            program: modern_program(),
        },
        decoration,
    )
}

pub(crate) fn modern_program() -> mcrs_minecraft_worldgen_terrain::ColumnProgram {
    mcrs_minecraft_worldgen_terrain::ColumnProgram {
        generator: mcrs_minecraft_worldgen_terrain::ColumnGenerator::Modern {
            surface: None,
            carver_blocks: mcrs_minecraft_worldgen_terrain::ModernCarverBlockIds::resolve(
                &blocks().0,
                [],
            ),
        },
        biomes: plains_biomes(),
        carvers: None,
    }
}

pub fn plains_biomes() -> mcrs_minecraft_worldgen_seed_map::ColumnBiomes {
    column_biomes(&mcrs_minecraft_biome::source::BiomeSource::Fixed {
        biome: mcrs_minecraft_registry_fixtures::biome_id(test_registries(), "minecraft:plains")
            .unwrap(),
    })
}

pub fn column_biomes(
    source: &mcrs_minecraft_biome::source::BiomeSource,
) -> mcrs_minecraft_worldgen_seed_map::ColumnBiomes {
    column_biomes_with(source, |multi| preset_tables().table_of(multi))
}

pub(crate) fn column_biomes_with(
    source: &mcrs_minecraft_biome::source::BiomeSource,
    multi_noise: impl FnOnce(
        &mcrs_minecraft_biome::source::MultiNoiseBiomeSource,
    ) -> Result<
        Arc<mcrs_minecraft_worldgen_seed_map::MultiNoiseBiomeTable>,
        mcrs_minecraft_worldgen_seed_map::BiomeTableError,
    >,
) -> mcrs_minecraft_worldgen_seed_map::ColumnBiomes {
    let end = mcrs_minecraft_worldgen_seed_map::EndBiomes::from_lookup(|key| {
        mcrs_minecraft_resource_id::Resolver::id(test_registries(), &key.into()).ok()
    })
    .expect("the corpus holds the End biomes");
    mcrs_minecraft_worldgen_seed_map::ColumnBiomes::new(source, multi_noise, end)
        .expect("the source resolves a biome sampler")
}

pub fn parameter_lists() -> &'static mcrs_minecraft_biome::parameter_list::ParameterLists {
    static LISTS: std::sync::OnceLock<mcrs_minecraft_biome::parameter_list::ParameterLists> =
        std::sync::OnceLock::new();
    LISTS.get_or_init(|| {
        mcrs_minecraft_biome::parameter_list::parameter_lists_of(test_registries())
            .expect("the loaded registries hold the parameter lists")
    })
}

pub fn preset_tables() -> &'static mcrs_minecraft_worldgen_terrain::PresetBiomeTables {
    static TABLES: LazyLock<mcrs_minecraft_worldgen_terrain::PresetBiomeTables> =
        LazyLock::new(|| {
            let mut diagnostics = mcrs_minecraft_registries::Diagnostics::default();
            mcrs_minecraft_worldgen_terrain::PresetBiomeTables::resolve(
                test_registries(),
                &mut diagnostics,
            )
            .unwrap_or_else(|| panic!("the corpus holds every preset biome: {diagnostics}"))
        });
    &TABLES
}

pub fn parameter_list_id(
    name: impl std::fmt::Display,
) -> mcrs_minecraft_resource_id::Id<
    mcrs_minecraft_worldgen_key::registry_keys::MultiNoiseBiomeSourceParameterList,
> {
    let name = name.to_string();
    let key = ResourceKeyBuf::from_location(
        ResourceLocationBuf::read(&name).unwrap_or_else(|e| panic!("{name}: {e}")),
    );
    mcrs_minecraft_resource_id::Resolver::id(test_registries(), &key)
        .unwrap_or_else(|e| panic!("{e}"))
}

pub fn flat_snapshot(
    col: ColumnPos,
    layout: ColumnLayout,
    section_block: impl Fn(i32) -> Option<VoxelId>,
    top: Option<i32>,
) -> FilledSnapshot {
    let sections: Vec<_> = layout
        .section_ys()
        .map(|section_y| {
            let block = section_block(section_y)?;
            Some((
                BlockPalette::Homogeneous(block),
                BiomePalette::Homogeneous(0),
            ))
        })
        .collect();
    let maps =
        mcrs_minecraft_heightmap::build_column_heightmaps(&sections, layout, flat_predicates());
    let terrain = match top {
        Some(top) => {
            let mut heights = ColumnHeights::new(layout.height(), layout.min_y());
            for x in 0..16 {
                for z in 0..16 {
                    heights.set(x, z, top);
                }
            }
            TerrainHeightmaps::new(heights.clone(), heights)
        }
        None => TerrainHeightmaps::new(maps.surface.0.clone(), maps.solid.0.clone()),
    };
    FilledSnapshot {
        col,
        layout,
        sections,
        terrain,
        maps,
        block_entities: Vec::new(),
        entities: Vec::new(),
        ticks: Vec::new(),
    }
}

pub fn region_of(
    center: ColumnPos,
    snapshot: impl Fn(ColumnPos) -> FilledSnapshot,
) -> RegionSnapshots {
    std::array::from_fn(|slot| Arc::new(snapshot(region_column(center, slot))))
}

pub fn beta_carver_table(
    source: &mcrs_minecraft_biome::source::BiomeSource,
) -> mcrs_minecraft_worldgen_terrain::CarverBiomeTable {
    let mcrs_minecraft_worldgen_seed_map::ColumnBiomes::Beta(beta) = column_biomes(source) else {
        panic!("a Beta biome source");
    };
    mcrs_minecraft_worldgen_terrain::CarverBiomeTable::beta(&beta, |_| {
        Arc::from([mcrs_minecraft_worldgen_carver::config::CarverConfig::BetaCave])
    })
}

fn flat_predicates() -> &'static mcrs_minecraft_heightmap::HeightmapPredicates {
    static PREDICATES: LazyLock<mcrs_minecraft_heightmap::HeightmapPredicates> =
        LazyLock::new(|| {
            mcrs_minecraft_heightmap::heightmap_predicates(blocks(), block_tags().unwrap())
        });
    &PREDICATES
}

pub fn world_states() -> &'static Arc<mcrs_minecraft_worldgen_feature::placer::WorldStates> {
    static STATES: LazyLock<Arc<mcrs_minecraft_worldgen_feature::placer::WorldStates>> =
        LazyLock::new(|| {
            let registries = biome_registry(&["minecraft:plains"]).unwrap();
            let states =
                mcrs_minecraft_worldgen_generator::resolver::world_states(&blocks().0, &registries)
                    .expect("the world states resolve");
            Arc::new(states)
        });
    &STATES
}

fn empty_program() -> Arc<mcrs_minecraft_worldgen_generator::feature_program::FeatureProgram> {
    static EMPTY: LazyLock<
        Arc<mcrs_minecraft_worldgen_generator::feature_program::FeatureProgram>,
    > = LazyLock::new(|| {
        let tables = mcrs_minecraft_worldgen_generator::features::FeatureTables {
            features: mcrs_minecraft_worldgen_feature::compile::FeatureSteps {
                token: Vec::new(),
                steps: Vec::new(),
                per_biome: Vec::new(),
            },
            biome_order: Vec::new(),
            climate: mcrs_minecraft_registry_fixtures::biomes_of(test_registries())
                .unwrap()
                .iter()
                .map(|(_, name, _)| (name.clone(), TEMPERATE))
                .collect(),
        };
        let program = mcrs_minecraft_worldgen_generator::feature_program::FeatureProgram::build(
            &tables,
            &mcrs_minecraft_worldgen_feature::compile::LoadedFeatures::default(),
            &blocks().0,
            test_registries(),
            0,
            None,
            world_states(),
        )
        .unwrap_or_else(|error| panic!("the empty feature program does not resolve: {error}"));
        Arc::new(program)
    });
    Arc::clone(&EMPTY)
}

pub const TEMPERATE: mcrs_minecraft_biome::biome_climate::BiomeClimate =
    mcrs_minecraft_biome::biome_climate::BiomeClimate {
        base_temperature: 1.0,
        frozen: false,
        has_precipitation: false,
    };
