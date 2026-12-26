use bevy_app::{App, Plugin};
use bevy_ecs::prelude::{SystemSet, any_with_component, resource_exists};
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_state::prelude::OnEnter;
use mcrs_minecraft_assets::AppState;
use mcrs_minecraft_engine_cells::TickDimensions;
use mcrs_minecraft_engine_dimensions::DimSpawnEnqueue;
use mcrs_minecraft_engine_generation::GenerationSet;
use mcrs_minecraft_engine_world::DimensionBuilders;

use crate::dimension_world::build_dimension_world;
use crate::generation_stage::RELEASABLE_COLUMNS;
use crate::plan_dimensions::{DimensionPlans, DimensionStructures, build_dimension_plans};
use crate::world_generation::{
    ReleasableColumns, WorldGeneration, build_world_generation, collect_world_columns,
    request_world_columns,
};
use mcrs_minecraft_core::Baked;

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DimensionPlanSet;

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WorldGenerationSet {
    Collect,
    Request,
}

#[derive(Clone, Copy, Debug)]
pub struct NoiseWorldgenPlugin {
    pub releasable_columns: usize,
}

impl Default for NoiseWorldgenPlugin {
    fn default() -> Self {
        Self {
            releasable_columns: RELEASABLE_COLUMNS,
        }
    }
}

impl Plugin for NoiseWorldgenPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<DimensionStructures>();
        app.insert_resource(ReleasableColumns(self.releasable_columns));
        app.add_systems(
            OnEnter(AppState::Playing),
            build_dimension_plans
                .in_set(DimensionPlanSet)
                .before(DimSpawnEnqueue)
                .run_if(resource_exists::<DimensionStructures>),
        );
        let mut builders = app.world_mut().get_resource_or_init::<DimensionBuilders>();
        builders.seed::<Baked<DimensionPlans>>();
        builders.add(build_dimension_world);
        builders.add_host(build_world_generation);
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
