use bevy_app::{App, Plugin};
use bevy_ecs::prelude::{SystemSet, any_with_component};
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_state::prelude::OnEnter;
use mcrs_minecraft_assets::AppState;
use mcrs_minecraft_engine_cells::TickDimensions;
use mcrs_minecraft_engine_dimension::DimSpawnEnqueue;
use mcrs_minecraft_engine_generation::GenerationSet;
use mcrs_minecraft_engine_world::DimensionBuilders;

use crate::flat_columns::{
    FlatGeneration, claim_flat_dimension, collect_flat_columns, request_flat_columns,
};
use crate::flat_plans::build_flat_plans;

#[derive(Clone, Copy, Debug, Default)]
pub struct FlatWorldgenPlugin;

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FlatGenerationSet {
    Collect,
    Request,
}

impl Plugin for FlatWorldgenPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            OnEnter(AppState::Playing),
            build_flat_plans.before(DimSpawnEnqueue),
        );
        app.world_mut()
            .get_resource_or_init::<DimensionBuilders>()
            .add_host(claim_flat_dimension);
        app.add_systems(
            TickDimensions,
            (
                collect_flat_columns
                    .in_set(FlatGenerationSet::Collect)
                    .before(GenerationSet::Deliver),
                request_flat_columns
                    .in_set(FlatGenerationSet::Request)
                    .after(GenerationSet::Route),
            )
                .run_if(any_with_component::<FlatGeneration>),
        );
    }
}
