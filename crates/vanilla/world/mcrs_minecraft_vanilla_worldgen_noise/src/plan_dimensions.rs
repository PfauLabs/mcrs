use std::collections::BTreeSet;
use std::ops::Range;
use std::sync::Arc;

use bevy_asset::AssetServer;
use bevy_ecs::prelude::Resource;
use bevy_ecs::world::World;
use bevy_tasks::AsyncComputeTaskPool;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_block_support::BlockSupport;
use mcrs_minecraft_core::Baked;
use mcrs_minecraft_engine_columns::BlockHeightmapPredicates;
use mcrs_minecraft_engine_dimensions::GeneratorFailure;
use mcrs_minecraft_engine_world::DimensionBuild;
use mcrs_minecraft_registries::{CurrentRegistries, Registries};
use mcrs_minecraft_resource::{ResourceLocation, rl};
use mcrs_minecraft_world_preset::DimensionRecipe;
use mcrs_minecraft_world_preset::GeneratorSpawn;
use mcrs_minecraft_world_preset::chunk_generator::{ChunkGenerator, DEFAULT_SEA_LEVEL};
use mcrs_minecraft_worldgen_density_router::RouterBuild;
use mcrs_minecraft_worldgen_generator::stages::DimensionWorldgen;
use mcrs_minecraft_worldgen_generator::world_tables::{
    DimensionInputs, StructureSource, WorldStructures, WorldTables,
};
use mcrs_minecraft_worldgen_seed_map::{SeedMap, climate_position};
use mcrs_minecraft_worldgen_structure::frozen::DimensionStructureTables;
use mcrs_minecraft_worldgen_terrain::{MissingTerrainTable, TerrainInputs, TerrainTables};
use mcrs_voxel::{ColumnPos, SectionPos};
use tracing::{error, warn};

use crate::read_templates::read_templates;

pub(crate) const NOISE: ResourceLocation<'static> = rl!("minecraft:noise");

#[derive(Resource)]
pub(crate) struct NoisePlan {
    pub(crate) pool: &'static AsyncComputeTaskPool,
    pub(crate) worldgen: DimensionWorldgen,
    pub(crate) rows: Range<i32>,
    pub(crate) report_as: String,
}

pub(crate) struct NoiseTables {
    terrain: TerrainTables,
    support: BlockSupport,
    asset_server: AssetServer,
}

impl NoiseTables {
    pub(crate) fn bake(
        registries: &Registries,
        blocks: &Blocks,
        predicates: &BlockHeightmapPredicates,
        asset_server: &AssetServer,
    ) -> Self {
        let terrain = TerrainTables::build(registries, predicates.0.clone());
        for missing in terrain.missing() {
            log_missing_terrain(missing);
        }
        let (support, issues) = BlockSupport::bake(blocks, registries);
        for issue in &issues {
            warn!("{issue}");
        }
        Self {
            terrain,
            support,
            asset_server: asset_server.clone(),
        }
    }
}

fn failure(text: impl std::fmt::Display) -> GeneratorFailure {
    GeneratorFailure::new(NOISE, text)
}

pub(crate) fn read(generator: &ChunkGenerator) -> Result<ChunkGenerator, GeneratorFailure> {
    match generator {
        ChunkGenerator::Noise(_) => Ok(generator.clone()),
        _ => Err(failure("the settings are not those of a noise generator")),
    }
}

pub(crate) fn plan(
    recipe: &DimensionRecipe,
    build: &DimensionBuild<'_>,
    dimension: &mut World,
) -> Result<(), GeneratorFailure> {
    let ChunkGenerator::Noise(generator) = &recipe.generator else {
        return Err(failure("the settings are not those of a noise generator"));
    };
    let (Some(registries), Some(blocks), Some(tables)) = (
        dimension.get_resource::<CurrentRegistries>(),
        dimension.get_resource::<Blocks>(),
        dimension.get_resource::<Baked<NoiseTables>>(),
    ) else {
        return Err(failure("the registries are not loaded"));
    };
    let pool = AsyncComputeTaskPool::try_get()
        .ok_or_else(|| failure("the async compute pool is not set up"))?;
    let name = build.dimension.location();
    let structures = match dimension.get_resource::<Baked<WorldStructures>>() {
        Some(world) => world
            .dimension(
                registries,
                &StructureSource {
                    dimension: name,
                    biomes: &generator.biome_source,
                    structures: recipe.structures,
                },
            )
            .map_err(failure)?,
        None => DimensionStructureTables::default(),
    };
    let inputs = DimensionInputs {
        name,
        generator: &recipe.generator,
        structures,
        min_y: build.type_config.min_y,
        section_count: build.type_config.section_count,
    };
    let templates = |names: &BTreeSet<_>| read_templates(&tables.asset_server, names);
    let world_tables = WorldTables::build(registries, std::slice::from_ref(&inputs), &templates)
        .map_err(failure)?;
    let terrain_inputs = TerrainInputs {
        tables: &tables.terrain,
        registries,
        blocks,
        seed: recipe.seed.cast_unsigned(),
        build: RouterBuild::default(),
    };
    let worldgen =
        DimensionWorldgen::build(&terrain_inputs, &world_tables, &inputs, &tables.support)
            .map_err(failure)?;
    let first = build.type_config.min_y >> SectionPos::BITS;
    let count = i32::try_from(build.type_config.section_count).map_err(failure)?;
    dimension.insert_resource(SeedMap::new(Arc::clone(&worldgen.structures)));
    dimension.insert_resource(NoisePlan {
        pool,
        worldgen,
        rows: first..first.saturating_add(count),
        report_as: name.to_string(),
    });
    Ok(())
}

pub(crate) fn spawn(_: &DimensionRecipe, dimension: &World) -> GeneratorSpawn {
    dimension
        .get_resource::<NoisePlan>()
        .map(|plan| &plan.worldgen.terrain.terrain.router)
        .filter(|router| router.has_spawn_target())
        .map_or_else(GeneratorSpawn::default, |router| {
            GeneratorSpawn::around(ColumnPos::from(climate_position(router)))
        })
}

pub(crate) fn sea_level(_: &DimensionRecipe, dimension: &World) -> i32 {
    dimension
        .get_resource::<NoisePlan>()
        .map_or(DEFAULT_SEA_LEVEL, |plan| {
            plan.worldgen.terrain.terrain.router.sea_level
        })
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
