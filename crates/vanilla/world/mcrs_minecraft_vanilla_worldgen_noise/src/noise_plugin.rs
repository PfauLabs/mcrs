use std::num::NonZeroUsize;

use bevy_app::{App, Plugin};
use bevy_ecs::prelude::{SystemSet, any_with_component};
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_state::prelude::OnEnter;
use mcrs_minecraft_assets::AppState;
use mcrs_minecraft_engine_cells::TickDimensions;
use mcrs_minecraft_engine_dimension::DimSpawnEnqueue;
use mcrs_minecraft_engine_generation::GenerationSet;
use mcrs_minecraft_engine_world::DimensionBuilders;
use mcrs_minecraft_worldgen_staging::WorldgenTemplates;

use crate::dimension_world::build_dimension_world;
use crate::generation_stage::available_threads;
use crate::plan_dimensions::build_dimension_plans;
use crate::world_generation::{
    GenerationThreads, WorldGeneration, build_world_generation, collect_world_columns,
    request_world_columns,
};

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DimensionPlanSet;

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WorldGenerationSet {
    Collect,
    Request,
}

pub struct NoiseWorldgenPlugin {
    pub threads_per_dimension: NonZeroUsize,
}

impl NoiseWorldgenPlugin {
    #[must_use]
    pub fn new(threads_per_dimension: NonZeroUsize) -> Self {
        Self {
            threads_per_dimension,
        }
    }
}

impl Default for NoiseWorldgenPlugin {
    fn default() -> Self {
        Self::new(available_threads())
    }
}

impl Plugin for NoiseWorldgenPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<WorldgenTemplates>();
        app.add_systems(
            OnEnter(AppState::Playing),
            build_dimension_plans
                .in_set(DimensionPlanSet)
                .before(DimSpawnEnqueue),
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
