use bevy_app::App;
use bevy_app::Plugin;
use mcrs_minecraft_engine_debug::DebugViewsPlugin;
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;

use crate::mob_debug_dimension_plugin::MobDebugDimensionPlugin;

#[derive(Debug)]
pub struct MobDebugPlugin;

impl Plugin for MobDebugPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<DebugViewsPlugin>() {
            app.add_plugins(DebugViewsPlugin);
        }
        app.add_dimension_plugin(MobDebugDimensionPlugin);
    }
}
