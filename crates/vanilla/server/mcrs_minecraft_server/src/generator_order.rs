use bevy_app::{App, Plugin};
use bevy_ecs::schedule::IntoScheduleConfigs;
use mcrs_minecraft_engine_cells::TickDimensions;
use mcrs_minecraft_engine_generation::GenerationSet;
use mcrs_minecraft_vanilla_worldgen_noise::WorldGenerationSet;

#[derive(Clone, Copy, Debug, Default)]
pub struct GeneratorOrderPlugin;

impl Plugin for GeneratorOrderPlugin {
    fn build(&self, app: &mut App) {
        app.configure_sets(
            TickDimensions,
            (
                GenerationSet::Collect.before(WorldGenerationSet::Collect),
                GenerationSet::Request.before(WorldGenerationSet::Request),
            ),
        );
    }
}
