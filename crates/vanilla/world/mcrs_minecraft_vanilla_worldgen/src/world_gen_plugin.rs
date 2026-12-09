use bevy_app::{App, Plugin};
use bevy_ecs::prelude::{SystemSet, any_with_component};
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_state::prelude::OnEnter;
use mcrs_minecraft_assets::AppState;
use mcrs_minecraft_engine_cells::TickDimensions;
use mcrs_minecraft_engine_dimension::DimSpawnEnqueue;
use mcrs_minecraft_engine_generation::GenerationSet;
use mcrs_minecraft_engine_world::DimensionBuilders;
use std::num::NonZeroUsize;

use crate::dimension_plans::build_dimension_plans;
use crate::dimension_world::build_dimension_world;
use crate::generation_stage::available_threads;
use crate::world_generation::{
    GenerationThreads, WorldGeneration, build_world_generation, collect_world_columns,
    request_world_columns,
};

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WorldGenerationSet {
    Collect,
    Request,
}

#[derive(Clone, Copy, Debug)]
pub struct WorldGenPlugin {
    pub threads_per_dimension: NonZeroUsize,
}

impl Default for WorldGenPlugin {
    fn default() -> Self {
        Self {
            threads_per_dimension: available_threads(),
        }
    }
}

impl Plugin for WorldGenPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            OnEnter(AppState::Playing),
            build_dimension_plans.before(DimSpawnEnqueue),
        );
        let mut builders = app.world_mut().get_resource_or_init::<DimensionBuilders>();
        builders.add(build_dimension_world);
        builders.add_host(build_world_generation);
        app.insert_resource(GenerationThreads(self.threads_per_dimension));
        app.add_systems(
            TickDimensions,
            (
                collect_world_columns
                    .in_set(WorldGenerationSet::Collect)
                    .before(GenerationSet::Deliver),
                request_world_columns
                    .in_set(WorldGenerationSet::Request)
                    .after(GenerationSet::Route),
            )
                .run_if(any_with_component::<WorldGeneration>),
        );
    }
}
