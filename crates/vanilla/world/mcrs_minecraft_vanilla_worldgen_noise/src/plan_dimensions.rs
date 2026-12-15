use std::collections::BTreeMap;

use bevy_app::AppExit;
use bevy_ecs::prelude::{Commands, Local, MessageWriter, Res, Resource};
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_dimension_environment::dimension_type::DimensionTypeFile;
use mcrs_minecraft_engine_columns::BlockHeightmapPredicates;
use mcrs_minecraft_engine_dimension::{DimensionList, DimensionTypeConfig};
use mcrs_minecraft_engine_dimensions::DimensionGenerators;
use mcrs_minecraft_random::WorldSeed;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_world_preset::chunk_generator::ChunkGenerator;
use mcrs_minecraft_worldgen_density_router::RouterBuild;
use mcrs_minecraft_worldgen_generator::stages::{DimensionWorldgen, DimensionWorldgenError};
use mcrs_minecraft_worldgen_generator::world_tables::{WorldTables, WorldgenInputs};
use mcrs_minecraft_worldgen_staging::WorldgenTemplates;
use mcrs_minecraft_worldgen_terrain::{
    MissingTerrainTable, TerrainInputs, TerrainPlanError, TerrainTables,
};
use tracing::{error, warn};

#[derive(Resource, Default)]
pub struct DimensionPlans(pub BTreeMap<ResourceLocationBuf, DimensionWorldgen>);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Unplanned {
    Skip,
    Exit,
}

pub(crate) fn build_dimension_plans(
    mut commands: Commands,
    (dimensions, list): (Res<DimensionGenerators>, Res<DimensionList>),
    templates: Res<WorldgenTemplates>,
    seed: Res<WorldSeed>,
    (blocks, predicates): (Res<Blocks>, Option<Res<BlockHeightmapPredicates>>),
    registries: Res<CurrentRegistries>,
    mut exit: MessageWriter<AppExit>,
    mut next_build: Local<RouterBuild>,
) {
    let Some(predicates) = predicates else {
        for key in list.keys().iter() {
            error!(dimension = %key.location(), "no heightmap predicates for this dimension; it will generate nothing");
        }
        commands.insert_resource(DimensionPlans::default());
        return;
    };
    let tables = match WorldTables::build(WorldgenInputs {
        registries: &registries,
        blocks: &blocks,
        templates: templates.0.clone(),
    }) {
        Ok(tables) => tables,
        Err(error) => {
            error!("{error}");
            exit.write(AppExit::error());
            return;
        }
    };
    let terrain_tables = TerrainTables::build(&registries, predicates.0.clone());
    for missing in terrain_tables.missing() {
        log_missing_terrain(missing);
    }

    let mut plans = DimensionPlans::default();
    for (key, dimension_type) in list.iter() {
        let dimension = key.location();
        let Some(generator) = dimensions.get(&list, key) else {
            warn!(%dimension, "no noise router for this dimension; it will generate nothing");
            continue;
        };
        let ChunkGenerator::Noise(_) = generator else {
            continue;
        };
        let Some(file) = registries
            .registry::<DimensionTypeFile>()
            .and_then(|types| types.get(dimension_type))
        else {
            error!(%dimension, "the dimension names a dimension type the registry does not hold");
            exit.write(AppExit::error());
            return;
        };
        let config = DimensionTypeConfig::new(file.min_y, file.height);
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
            generator,
            config.min_y,
            config.section_count,
        ) {
            Ok(worldgen) => {
                plans.0.insert(dimension.clone(), worldgen);
            }
            Err(DimensionWorldgenError::Terrain(error)) => match unplanned(dimension, &error) {
                Unplanned::Skip => {}
                Unplanned::Exit => {
                    exit.write(AppExit::error());
                    return;
                }
            },
            Err(DimensionWorldgenError::Features(error)) => {
                error!(%dimension, "{error}");
                exit.write(AppExit::error());
                return;
            }
        }
    }
    commands.insert_resource(plans);
}

fn unplanned(dimension: &ResourceLocationBuf, error: &TerrainPlanError) -> Unplanned {
    if error.is_invalid_data_pack() {
        error!(%dimension, "{error}");
        return Unplanned::Exit;
    }
    match error {
        TerrainPlanError::MissingNames(diagnostics) => {
            error!(%dimension, %diagnostics, "the registries lack a name worldgen needs; it will generate nothing");
            return Unplanned::Skip;
        }
        TerrainPlanError::UnknownNoiseSettings { settings } => error!(
            %dimension, id = ?settings,
            "the dimension names noise settings the registry does not number"
        ),
        TerrainPlanError::RouterCompile(error) => error!(
            %dimension, %error,
            "the noise settings did not compile; this dimension will generate nothing"
        ),
        _ => {}
    }
    warn!(%dimension, "no noise router for this dimension; it will generate nothing");
    Unplanned::Skip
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
