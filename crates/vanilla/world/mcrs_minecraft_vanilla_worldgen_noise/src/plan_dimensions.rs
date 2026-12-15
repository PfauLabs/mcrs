use std::collections::BTreeMap;

use bevy_app::AppExit;
use bevy_ecs::prelude::{Commands, Local, MessageWriter, Res, Resource};
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_engine_columns::BlockHeightmapPredicates;
use mcrs_minecraft_engine_dimension::DimensionList;
use mcrs_minecraft_engine_dimensions::DimensionGenerators;
use mcrs_minecraft_random::WorldSeed;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_world_preset::chunk_generator::ChunkGenerator;
use mcrs_minecraft_worldgen_density_router::RouterBuild;
use mcrs_minecraft_worldgen_staging::{Decoration, WorldgenTemplates};
use mcrs_minecraft_worldgen_terrain::{
    MissingTerrainTable, TerrainInputs, TerrainPlan, TerrainPlanError, TerrainTables,
};
use tracing::{error, warn};

pub struct DimensionPlan {
    pub terrain: TerrainPlan,
}

#[derive(Resource, Default)]
pub struct DimensionPlans(pub BTreeMap<ResourceLocationBuf, DimensionPlan>);

#[derive(Resource)]
pub(crate) struct DimensionDecorations<D: Decoration>(pub(crate) BTreeMap<ResourceLocationBuf, D>);

impl<D: Decoration> Default for DimensionDecorations<D> {
    fn default() -> Self {
        Self(BTreeMap::new())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Unplanned {
    Skip,
    Exit,
}

pub(crate) fn build_dimension_plans<D: Decoration>(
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
        commands.insert_resource(DimensionDecorations::<D>::default());
        return;
    };
    let tables = match D::tables(&registries, &blocks, templates.0.clone()) {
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
    let mut decorations = DimensionDecorations::<D>::default();
    for key in list.keys().iter() {
        let dimension = key.location();
        let Some(generator) = dimensions.get(&list, key) else {
            warn!(%dimension, "no noise router for this dimension; it will generate nothing");
            continue;
        };
        let ChunkGenerator::Noise(noise) = generator else {
            continue;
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
        let carvers = match TerrainPlan::carvers(&terrain_tables, dimension, generator) {
            Ok(carvers) => carvers,
            Err(error) => match unplanned(dimension, &error) {
                Unplanned::Skip => continue,
                Unplanned::Exit => {
                    exit.write(AppExit::error());
                    return;
                }
            },
        };
        let decoration = match D::plan(
            &tables,
            &registries,
            &blocks,
            seed.0,
            dimension,
            &noise.biome_source,
        ) {
            Ok(decoration) => decoration,
            Err(error) => {
                error!(%dimension, "{error}");
                exit.write(AppExit::error());
                return;
            }
        };
        match TerrainPlan::build(&inputs, dimension, carvers, decoration.structure_tables()) {
            Ok(terrain) => {
                plans.0.insert(dimension.clone(), DimensionPlan { terrain });
                decorations.0.insert(dimension.clone(), decoration);
            }
            Err(error) => match unplanned(dimension, &error) {
                Unplanned::Skip => {}
                Unplanned::Exit => {
                    exit.write(AppExit::error());
                    return;
                }
            },
        }
    }
    commands.insert_resource(plans);
    commands.insert_resource(decorations);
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
