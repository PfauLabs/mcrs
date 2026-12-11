use bevy_app::{App, Plugin};
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;
use mcrs_minecraft_vanilla_death::DeathDropsPlugin;

pub struct VanillaDeathDropsPlugin;

impl Plugin for VanillaDeathDropsPlugin {
    fn build(&self, app: &mut App) {
        app.add_dimension_plugin(DeathDropsPlugin);
    }
}
