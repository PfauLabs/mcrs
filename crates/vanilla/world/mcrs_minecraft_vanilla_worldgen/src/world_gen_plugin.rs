use bevy_app::{App, Plugin};
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_state::prelude::OnEnter;
use mcrs_minecraft_assets::AppState;
use mcrs_minecraft_engine_world::DimensionBuilders;
use mcrs_minecraft_vanilla_worldgen_noise::{DimensionPlanSet, NoiseWorldgenPlugin};
use mcrs_minecraft_worldgen_generator::stages::FeatureDecoration;
use std::num::NonZeroUsize;

use crate::saved_monuments::build_monument_world;
use crate::write_templates::write_templates;

#[derive(Clone, Copy, Debug)]
pub struct WorldGenPlugin {
    pub threads_per_dimension: NonZeroUsize,
}

impl Default for WorldGenPlugin {
    fn default() -> Self {
        let noise = NoiseWorldgenPlugin::<FeatureDecoration>::default();
        Self {
            threads_per_dimension: noise.threads_per_dimension,
        }
    }
}

impl Plugin for WorldGenPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(NoiseWorldgenPlugin::<FeatureDecoration>::new(
            self.threads_per_dimension,
        ));
        app.add_systems(
            OnEnter(AppState::Playing),
            write_templates.before(DimensionPlanSet),
        );
        app.world_mut()
            .get_resource_or_init::<DimensionBuilders>()
            .add(build_monument_world);
    }
}
