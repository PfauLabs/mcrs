use bevy_app::{App, Plugin};
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;
use mcrs_minecraft_engine_shared::{PersistScope, PersistedAppExt};

use crate::pending_spawn_search::{
    PENDING_SPAWN_SEARCH_KEYS, apply_pending_spawn_search, capture_pending_spawn_search,
};
use crate::respawn_plugin::RespawnPlugin;
use crate::spawn_residency::SpawnResidency;

#[derive(Debug, PartialEq, Eq)]
pub struct VanillaRespawnPlugin {
    pub join_distance: u8,
    pub residency: SpawnResidency,
}

impl Default for VanillaRespawnPlugin {
    fn default() -> Self {
        Self {
            join_distance: 3,
            residency: SpawnResidency::OnDemand,
        }
    }
}

impl Plugin for VanillaRespawnPlugin {
    fn build(&self, app: &mut App) {
        if let Err(err) = app.register_persisted_codec(
            PENDING_SPAWN_SEARCH_KEYS,
            PersistScope::TravelOnly,
            capture_pending_spawn_search,
            apply_pending_spawn_search,
        ) {
            tracing::error!("spawn search codec not registered: {err}");
        }
        app.add_dimension_plugin(RespawnPlugin {
            join_distance: self.join_distance,
            residency: self.residency,
        });
    }
}
