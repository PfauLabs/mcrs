use std::marker::PhantomData;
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
use mcrs_minecraft_worldgen_staging::{Decoration, NoDecoration, WorldgenTemplates};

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

pub struct NoiseWorldgenPlugin<D: Decoration = NoDecoration> {
    pub threads_per_dimension: NonZeroUsize,
    decoration: PhantomData<fn() -> D>,
}

impl<D: Decoration> NoiseWorldgenPlugin<D> {
    #[must_use]
    pub fn new(threads_per_dimension: NonZeroUsize) -> Self {
        Self {
            threads_per_dimension,
            decoration: PhantomData,
        }
    }
}

impl<D: Decoration> Default for NoiseWorldgenPlugin<D> {
    fn default() -> Self {
        Self::new(available_threads())
    }
}

impl<D: Decoration> Plugin for NoiseWorldgenPlugin<D> {
    fn build(&self, app: &mut App) {
        app.init_resource::<WorldgenTemplates>();
        app.add_systems(
            OnEnter(AppState::Playing),
            build_dimension_plans::<D>
                .in_set(DimensionPlanSet)
                .before(DimSpawnEnqueue),
        );
        let mut builders = app.world_mut().get_resource_or_init::<DimensionBuilders>();
        builders.add(build_dimension_world::<D>);
        builders.add_host(build_world_generation::<D>);
        app.insert_resource(GenerationThreads(self.threads_per_dimension));
        app.add_systems(
            TickDimensions,
            (
                collect_world_columns::<D>
                    .in_set(WorldGenerationSet::Collect)
                    .before(GenerationSet::Deliver),
                request_world_columns::<D>
                    .in_set(WorldGenerationSet::Request)
                    .after(GenerationSet::Route),
            )
                .run_if(any_with_component::<WorldGeneration<D>>),
        );
    }
}
