use std::collections::BTreeMap;

use bevy_app::AppExit;
use bevy_ecs::prelude::{Commands, Local, MessageWriter, Res, ResMut, Resource};
use mcrs_minecraft_biome::source::BiomeSource;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_block_support::BlockSupport;
use mcrs_minecraft_dimension_environment::dimension_type::DimensionTypeFile;
use mcrs_minecraft_engine_columns::BlockHeightmapPredicates;
use mcrs_minecraft_engine_dimension::{DimensionList, DimensionTypeConfig};
use mcrs_minecraft_engine_dimensions::DimensionGenerators;
use mcrs_minecraft_random::WorldSeed;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_world_preset::chunk_generator::ChunkGenerator;
use mcrs_minecraft_world_preset::dimension::StructureGeneration;
use mcrs_minecraft_worldgen_density_router::RouterBuild;
use mcrs_minecraft_worldgen_generator::stages::DimensionWorldgen;
use mcrs_minecraft_worldgen_generator::world_tables::{WorldTables, WorldgenInputs};
use mcrs_minecraft_worldgen_staging::WorldgenTemplates;
use mcrs_minecraft_worldgen_terrain::{MissingTerrainTable, TerrainInputs, TerrainTables};
use tracing::{error, warn};

#[derive(Resource, Default)]
pub struct DimensionPlans(pub BTreeMap<ResourceLocationBuf, DimensionWorldgen>);

pub fn structure_sources(generators: &DimensionGenerators) -> impl Iterator<Item = &BiomeSource> {
    generators.0.iter().filter_map(|generation| {
        match (&generation.generator, generation.structures) {
            (ChunkGenerator::Noise(generator), StructureGeneration::On) => {
                Some(&generator.biome_source)
            }
            _ => None,
        }
    })
}

pub(crate) fn build_dimension_plans(
    mut commands: Commands,
    (dimensions, list): (Res<DimensionGenerators>, Res<DimensionList>),
    templates: Option<ResMut<WorldgenTemplates>>,
    seed: Res<WorldSeed>,
    (blocks, predicates): (Res<Blocks>, Option<Res<BlockHeightmapPredicates>>),
    registries: Res<CurrentRegistries>,
    mut exit: MessageWriter<AppExit>,
    mut next_build: Local<RouterBuild>,
) {
    let Some(mut templates) = templates else {
        error!("the structure templates were already handed to an earlier build of the plans");
        exit.write(AppExit::error());
        return;
    };
    let Some(predicates) = predicates else {
        for key in list.keys().iter() {
            error!(dimension = %key.location(), "no heightmap predicates for this dimension; it will generate nothing");
        }
        commands.insert_resource(DimensionPlans::default());
        return;
    };
    let templates = std::mem::take(&mut templates.0);
    commands.remove_resource::<WorldgenTemplates>();
    let tables = match WorldTables::build(WorldgenInputs {
        registries: &registries,
        blocks: &blocks,
        templates,
        structure_sources: structure_sources(&dimensions).collect(),
    }) {
        Ok(tables) => tables,
        Err(error) => {
            error!("{error}");
            exit.write(AppExit::error());
            return;
        }
    };
    let terrain_tables = TerrainTables::build(&registries, predicates.0.clone());
    let (support, issues) = BlockSupport::bake(&blocks, &registries);
    for issue in &issues {
        warn!("{issue}");
    }
    for missing in terrain_tables.missing() {
        log_missing_terrain(missing);
    }
    let no_noise_settings = terrain_tables
        .missing()
        .iter()
        .any(|missing| matches!(missing, MissingTerrainTable::NoiseSettings));

    let mut plans = DimensionPlans::default();
    for (key, dimension_type) in list.iter() {
        let dimension = key.location();
        let Some(generation) = dimensions.get(&list, key) else {
            warn!(%dimension, "no noise router for this dimension; it will generate nothing");
            continue;
        };
        let ChunkGenerator::Noise(_) = generation.generator else {
            continue;
        };
        if no_noise_settings {
            exit.write(AppExit::error());
            return;
        }
        let Some(config) = registries
            .registry::<DimensionTypeFile>()
            .and_then(|types| types.get(dimension_type))
            .map(DimensionTypeConfig::of)
        else {
            error!(%dimension, "the dimension names a dimension type the registry does not hold");
            exit.write(AppExit::error());
            return;
        };
        let build = *next_build;
        *next_build = build.next();
        let inputs = TerrainInputs {
            tables: &terrain_tables,
            registries: &registries,
            blocks: &blocks,
            seed: seed.0,
            build,
        };
        match DimensionWorldgen::build(
            &inputs,
            &tables,
            dimension,
            generation,
            config.min_y,
            config.section_count,
            &support,
        ) {
            Ok(worldgen) => {
                plans.0.insert(dimension.clone(), worldgen);
            }
            Err(error) => {
                error!(%dimension, "{error}");
                exit.write(AppExit::error());
                return;
            }
        }
    }
    commands.insert_resource(plans);
}

fn log_missing_terrain(missing: &MissingTerrainTable) {
    match missing {
        MissingTerrainTable::Carvers => error!(
            "the registries declare no carver registry with its tags or no biome registry; no dimension gets a carver table"
        ),
        MissingTerrainTable::PresetTables(diagnostics) => error!(
            %diagnostics,
            "no multi-noise preset table; a preset dimension gets no carver table"
        ),
        MissingTerrainTable::NoiseSettings => error!(
            "the registries declare no noise settings registry; no dimension gets a noise router"
        ),
        other => error!(?other, "a worldgen table is missing"),
    }
}
