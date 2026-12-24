use bevy_app::{App, Plugin};
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_state::prelude::OnEnter;
use mcrs_minecraft_assets::AppState;
use mcrs_minecraft_engine_world::DimensionBuilders;
use mcrs_minecraft_vanilla_worldgen_noise::{DimensionPlanSet, NoiseWorldgenPlugin};

use crate::saved_monuments::build_monument_world;
use crate::write_templates::write_templates;

#[derive(Clone, Copy, Debug, Default)]
pub struct WorldGenPlugin {
    pub noise: NoiseWorldgenPlugin,
}

impl Plugin for WorldGenPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(self.noise);
        app.add_systems(
            OnEnter(AppState::Playing),
            write_templates.before(DimensionPlanSet),
        );
        app.world_mut()
            .get_resource_or_init::<DimensionBuilders>()
            .add(build_monument_world);
    }
}
