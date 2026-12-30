use bevy_app::{App, Plugin};
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;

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
        app.add_dimension_plugin(RespawnPlugin {
            join_distance: self.join_distance,
            residency: self.residency,
        });
    }
}
