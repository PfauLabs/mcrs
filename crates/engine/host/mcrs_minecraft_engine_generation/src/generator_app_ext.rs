use bevy_app::App;
use bevy_ecs::entity::Entity;
use bevy_ecs::prelude::any_with_component;
use bevy_ecs::resource::Resource;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::world::World;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_engine_cells::{GenerationClaim, TickDimensions};
use mcrs_minecraft_engine_columns::BlockHeightmapPredicates;
use mcrs_minecraft_engine_dimensions::{
    DimensionTemplate, GeneratorFailure, GeneratorType, GeneratorTypes,
};
use mcrs_minecraft_engine_world::{DimensionBuild, StageHosts};
use mcrs_minecraft_random::WorldSeed;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_world_preset::DimensionRecipe;
use mcrs_minecraft_world_preset::GeneratorSpawn;
use mcrs_minecraft_world_preset::chunk_generator::{ChunkGenerator, DEFAULT_SEA_LEVEL};
use mcrs_minecraft_worldgen_column::{ColumnGenerator, PlanInputs};
use mcrs_minecraft_worldgen_key::biome_keys::THE_VOID;

use crate::column_driver::{ColumnDriver, ColumnTables, collect_columns, request_columns};
use crate::generation_plugin::{GenerationPlugin, GenerationSet};

pub trait GeneratorAppExt {
    fn add_generator<G: ColumnGenerator>(&mut self) -> &mut Self;

    fn add_generator_type(&mut self, row: GeneratorType) -> &mut Self;
}

impl GeneratorAppExt for App {
    fn add_generator<G: ColumnGenerator>(&mut self) -> &mut Self {
        self.add_generator_type(GeneratorType {
            id: G::TYPE,
            read: read::<G>,
            plan: plan::<G>,
            spawn: spawn::<G>,
            sea_level: sea_level::<G>,
            attach: attach::<G>,
        });
        self.add_systems(
            TickDimensions,
            (
                collect_columns::<G>
                    .in_set(GenerationSet::Collect)
                    .before(GenerationSet::Deliver)
                    .ambiguous_with(GenerationSet::Collect),
                request_columns::<G>
                    .in_set(GenerationSet::Request)
                    .after(GenerationSet::Route)
                    .ambiguous_with(GenerationSet::Request),
            )
                .run_if(any_with_component::<ColumnDriver<G>>),
        )
    }

    fn add_generator_type(&mut self, row: GeneratorType) -> &mut Self {
        if !self.is_plugin_added::<GenerationPlugin>() {
            self.add_plugins(GenerationPlugin);
        }
        self.world_mut()
            .get_resource_or_init::<GeneratorTypes>()
            .add(row);
        self
    }
}

#[derive(Resource)]
struct BuiltPlan<G: ColumnGenerator> {
    plan: G::Plan,
    tables: ColumnTables,
}

fn settings<G: ColumnGenerator>(generator: &ChunkGenerator) -> Result<G, GeneratorFailure> {
    G::from_chunk_generator(generator).map_err(|error| GeneratorFailure::new(G::TYPE, error))
}

fn failure<G: ColumnGenerator>(text: &str) -> GeneratorFailure {
    GeneratorFailure::new(G::TYPE, text)
}

fn read<G: ColumnGenerator>(
    generator: &ChunkGenerator,
) -> Result<ChunkGenerator, GeneratorFailure> {
    DimensionTemplate::new(settings::<G>(generator)?).generator
}

fn plan<G: ColumnGenerator>(
    recipe: &DimensionRecipe,
    build: &DimensionBuild<'_>,
    dimension: &mut World,
) -> Result<(), GeneratorFailure> {
    let settings = settings::<G>(&recipe.generator)?;
    let layout = build
        .type_config
        .layout()
        .ok_or_else(|| failure::<G>("the dimension type gives no column extent"))?;
    let ((blocks, predicates), registries) = dimension
        .get_resource::<Blocks>()
        .zip(dimension.get_resource::<BlockHeightmapPredicates>())
        .zip(dimension.get_resource::<CurrentRegistries>())
        .ok_or_else(|| failure::<G>("the registries are not loaded"))?;
    let inputs = PlanInputs {
        seed: WorldSeed(recipe.seed.cast_unsigned()),
        layout,
        blocks,
        registries,
        predicates: &predicates.0,
    };
    let plan = settings
        .plan(&inputs)
        .map_err(|error| GeneratorFailure::new(G::TYPE, error))?;
    let tables = ColumnTables {
        layout,
        states: blocks.state_count(),
        predicates: predicates.0.clone(),
        biome: inputs
            .biome(THE_VOID.location())
            .map_err(|error| GeneratorFailure::new(G::TYPE, error))?,
    };
    dimension.insert_resource(BuiltPlan::<G> { plan, tables });
    Ok(())
}

fn spawn<G: ColumnGenerator>(recipe: &DimensionRecipe, dimension: &World) -> GeneratorSpawn {
    settings::<G>(&recipe.generator)
        .ok()
        .zip(dimension.get_resource::<BuiltPlan<G>>())
        .map_or_else(GeneratorSpawn::default, |(settings, built)| {
            settings.spawn(&built.plan, built.tables.layout)
        })
}

fn sea_level<G: ColumnGenerator>(recipe: &DimensionRecipe, dimension: &World) -> i32 {
    settings::<G>(&recipe.generator)
        .ok()
        .zip(dimension.get_resource::<BuiltPlan<G>>())
        .map_or(DEFAULT_SEA_LEVEL, |(settings, built)| {
            settings.sea_level(&built.plan)
        })
}

fn attach<G: ColumnGenerator>(host: &mut World, label: Entity, dimension: &mut World) {
    if let Some(BuiltPlan { plan, tables }) = dimension.remove_resource::<BuiltPlan<G>>() {
        let driver = ColumnDriver::<G>::new(plan, tables, StageHosts::of(host).cells);
        host.entity_mut(label).insert((GenerationClaim, driver));
    }
}
