use bevy_app::{App, Plugin};
use bevy_ecs::schedule::IntoScheduleConfigs;
use mcrs_minecraft_engine_cells::TickDimensions;
use mcrs_minecraft_vanilla_worldgen_flat::FlatGenerationSet;
use mcrs_minecraft_vanilla_worldgen_noise::WorldGenerationSet;

#[derive(Clone, Copy, Debug, Default)]
pub struct GeneratorOrderPlugin;

impl Plugin for GeneratorOrderPlugin {
    fn build(&self, app: &mut App) {
        app.configure_sets(
            TickDimensions,
            (
                FlatGenerationSet::Collect.before(WorldGenerationSet::Collect),
                FlatGenerationSet::Request.before(WorldGenerationSet::Request),
            ),
        );
    }
}
