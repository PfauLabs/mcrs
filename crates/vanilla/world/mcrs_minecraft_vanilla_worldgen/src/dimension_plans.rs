use std::collections::BTreeMap;

use bevy_app::AppExit;
use bevy_asset::{AssetServer, Assets};
use bevy_ecs::prelude::{Commands, Local, MessageWriter, Res, Resource};
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_engine_columns::BlockHeightmapPredicates;
use mcrs_minecraft_engine_dimension::{DimensionList, WorldSeed};
use mcrs_minecraft_engine_dimensions::DimensionGenerators;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_world_preset::chunk_generator::ChunkGenerator;
use mcrs_minecraft_worldgen_density_router::RouterBuild;
use mcrs_minecraft_worldgen_generator::dimension_plan::DimensionPlan;
use mcrs_minecraft_worldgen_generator::plan_error::PlanError;
use mcrs_minecraft_worldgen_generator::template_names::named_templates;
use mcrs_minecraft_worldgen_generator::world_tables::{MissingTable, WorldTables, WorldgenInputs};
use mcrs_minecraft_worldgen_terrain::{
    MissingTerrainTable, TerrainInputs, TerrainPlanError, TerrainTables,
};
use tracing::{error, warn};

use crate::template_asset::TemplateAsset;
use crate::template_handle::template_handle;

#[derive(Resource, Default)]
pub struct DimensionPlans(pub BTreeMap<ResourceLocationBuf, DimensionPlan>);

pub(crate) fn build_dimension_plans(
    mut commands: Commands,
    (dimensions, list): (Res<DimensionGenerators>, Res<DimensionList>),
    (asset_server, templates): (Res<AssetServer>, Res<Assets<TemplateAsset>>),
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
    let template_names = match named_templates(&registries) {
        Ok(names) => names,
        Err(error) => {
            error!("the loaded registries cannot list their templates: {error}");
            exit.write(AppExit::error());
            return;
        }
    };
    let templates = template_names
        .into_iter()
        .filter_map(|id| {
            let handle = template_handle(&asset_server, &id)?;
            Some((id, templates.get(&handle)?.template.clone()))
        })
        .collect();
    let tables = match WorldTables::build(WorldgenInputs {
        registries: &registries,
        blocks: &blocks,
        templates,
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
    for missing in tables.missing() {
        log_missing(missing);
    }

    let mut plans = DimensionPlans::default();
    for key in list.keys().iter() {
        let dimension = key.location();
        let Some(generator) = dimensions.get(&list, key) else {
            warn!(%dimension, "no noise router for this dimension; it will generate nothing");
            continue;
        };
        if !matches!(generator, ChunkGenerator::Noise(_)) {
            continue;
        }
        let build = *next_build;
        *next_build = build.next();
        let inputs = TerrainInputs {
            tables: &terrain_tables,
            registries: &registries,
            blocks: &blocks,
            seed: seed.0,
            build,
        };
        match DimensionPlan::build(&inputs, &tables, dimension, generator) {
            Ok(plan) => {
                plans.0.insert(dimension.clone(), plan);
            }
            Err(error) if error.is_invalid_data_pack() => {
                error!(%dimension, "{error}");
                exit.write(AppExit::error());
                return;
            }
            Err(error) => log_unplanned(dimension, &error),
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

fn log_missing(missing: &MissingTable) {
    match missing {
        MissingTable::Structures => error!(
            "the registries declare no structure set, structure, template pool or biome registry; no dimension gets structures"
        ),
        MissingTable::Features => error!(
            "the registries declare no feature, placed feature, processor list, block state provider or biome registry; no dimension gets a feature program"
        ),
        other => error!(?other, "a worldgen table is missing"),
    }
}

fn log_unplanned(dimension: &ResourceLocationBuf, error: &PlanError) {
    match error {
        PlanError::Terrain(TerrainPlanError::MissingNames(diagnostics)) => {
            error!(%dimension, %diagnostics, "the registries lack a name worldgen needs; it will generate nothing");
            return;
        }
        PlanError::Terrain(TerrainPlanError::UnknownNoiseSettings { settings }) => error!(
            %dimension, id = ?settings,
            "the dimension names noise settings the registry does not number"
        ),
        PlanError::Terrain(TerrainPlanError::RouterCompile(error)) => error!(
            %dimension, %error,
            "the noise settings did not compile; this dimension will generate nothing"
        ),
        _ => {}
    }
    warn!(%dimension, "no noise router for this dimension; it will generate nothing");
}
