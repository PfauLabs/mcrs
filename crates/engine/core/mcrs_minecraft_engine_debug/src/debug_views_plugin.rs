use bevy_app::App;
use bevy_app::Plugin;
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;
use mcrs_minecraft_engine_shared::PersistScope;
use mcrs_minecraft_engine_shared::PersistedAppExt;

use crate::debug_dimension_plugin::DebugDimensionPlugin;
use crate::debug_subscription::DebugSubscription;

const DEBUG_SUBSCRIPTION_KEYS: &[&str] = &["mcrs:debug_subscription"];

#[derive(Debug)]
pub struct DebugViewsPlugin;

impl Plugin for DebugViewsPlugin {
    fn build(&self, app: &mut App) {
        if let Err(error) = app.register_persisted::<DebugSubscription>(
            DEBUG_SUBSCRIPTION_KEYS,
            PersistScope::TravelOnly,
        ) {
            tracing::error!("debug subscription codec not registered: {error}");
        }
        app.add_dimension_plugin(DebugDimensionPlugin);
    }
}
