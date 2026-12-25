use std::collections::{BTreeMap, BTreeSet};

use bevy_app::AppExit;
use bevy_asset::AssetServer;
use bevy_ecs::prelude::{Commands, Local, MessageWriter, Res, ResMut, Resource};
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_block_support::BlockSupport;
use mcrs_minecraft_core::Baked;
use mcrs_minecraft_dimension_environment::dimension_type::DimensionTypeFile;
use mcrs_minecraft_engine_columns::BlockHeightmapPredicates;
use mcrs_minecraft_engine_dimension::{DimensionList, DimensionTypeConfig};
use mcrs_minecraft_engine_dimensions::DimensionGenerators;
use mcrs_minecraft_random::WorldSeed;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_world_preset::chunk_generator::ChunkGenerator;
use mcrs_minecraft_worldgen_density_router::RouterBuild;
use mcrs_minecraft_worldgen_generator::stages::DimensionWorldgen;
use mcrs_minecraft_worldgen_generator::world_tables::{DimensionInputs, WorldTables};
use mcrs_minecraft_worldgen_structure::frozen::DimensionStructureTables;
use mcrs_minecraft_worldgen_terrain::{MissingTerrainTable, TerrainInputs, TerrainTables};
use tracing::{error, warn};

use crate::read_templates::read_templates;

#[derive(Default)]
pub struct DimensionPlans(pub BTreeMap<ResourceLocationBuf, DimensionWorldgen>);

#[derive(Resource, Default)]
pub struct DimensionStructures(pub BTreeMap<ResourceLocationBuf, DimensionStructureTables>);

pub(crate) fn build_dimension_plans(
    mut commands: Commands,
    (dimensions, list): (Res<DimensionGenerators>, Res<DimensionList>),
    (asset_server, mut structures): (Res<AssetServer>, ResMut<DimensionStructures>),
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
        commands.insert_resource(Baked::new(DimensionPlans::default()));
        return;
    };
    let mut structures = std::mem::take(&mut structures.0);
    let mut noise_dimensions = Vec::new();
    for (key, dimension_type) in list.iter() {
        let name = key.location();
        let Some(entry) = dimensions.get(&list, key) else {
            warn!(dimension = %name, "no noise router for this dimension; it will generate nothing");
            continue;
        };
        let ChunkGenerator::Noise(_) = entry.generator else {
            continue;
        };
        let Some(config) = registries
            .registry::<DimensionTypeFile>()
            .and_then(|types| types.get(dimension_type))
            .map(DimensionTypeConfig::of)
        else {
            error!(dimension = %name, "the dimension names a dimension type the registry does not hold");
            exit.write(AppExit::error());
            return;
        };
        noise_dimensions.push(DimensionInputs {
            name,
            generator: &entry.generator,
            structures: structures.remove(name).unwrap_or_default(),
            min_y: config.min_y,
            section_count: config.section_count,
        });
    }
    let templates = |names: &BTreeSet<_>| read_templates(&asset_server, names);
    let tables = match WorldTables::build(&registries, &noise_dimensions, &templates) {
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
    if no_noise_settings && !noise_dimensions.is_empty() {
        exit.write(AppExit::error());
        return;
    }

    let mut plans = BTreeMap::new();
    for dimension in &noise_dimensions {
        let build = *next_build;
        *next_build = build.next();
        let inputs = TerrainInputs {
            tables: &terrain_tables,
            registries: &registries,
            blocks: &blocks,
            seed: seed.0,
            build,
        };
        match DimensionWorldgen::build(&inputs, &tables, dimension, &support) {
            Ok(worldgen) => {
                plans.insert(dimension.name.clone(), worldgen);
            }
            Err(error) => {
                error!(dimension = %dimension.name, "{error}");
                exit.write(AppExit::error());
                return;
            }
        }
    }
    commands.insert_resource(Baked::new(DimensionPlans(plans)));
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
