use bevy_app::{App, Plugin};
use mcrs_minecraft_engine_generation::GeneratorAppExt;
use mcrs_minecraft_worldgen_flat::FlatGenerator;

#[derive(Clone, Copy, Debug, Default)]
pub struct FlatWorldgenPlugin;

impl Plugin for FlatWorldgenPlugin {
    fn build(&self, app: &mut App) {
        app.add_generator::<FlatGenerator>();
    }
}
