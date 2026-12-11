#![expect(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    reason = "an application has no caller to return an error to"
)]
#![recursion_limit = "256"]

use bevy::app::PluginGroupBuilder;
use bevy::prelude::*;

#[cfg(target_os = "macos")]
pub mod app_nap;
mod client_terrain_plugin;
pub mod config;
#[cfg(all(feature = "control", unix))]
pub mod control;
#[cfg(not(target_family = "wasm"))]
pub mod game_directory;
pub mod hand_keys_plugin;
pub mod input;
pub mod options;
mod show_world;
pub mod vanilla;
#[cfg(target_family = "wasm")]
pub mod web;
#[cfg(not(target_family = "wasm"))]
pub mod window_options;

pub use client_terrain_plugin::ClientTerrainPlugin;
pub use show_world::show_world;

pub struct ClientPlugins(pub config::Knobs);

impl PluginGroup for ClientPlugins {
    fn build(self) -> PluginGroupBuilder {
        PluginGroupBuilder::start::<Self>()
            .add(vanilla::VanillaAssetsPlugin)
            .add(input::ClientInputPlugin)
            .add(hand_keys_plugin::HandKeysPlugin)
            .add(options::ClientOptionsPlugin {
                options: self.0.options(),
                file: self.0.options_file(),
                gui_scale: self.0.gui_scale(),
            })
            .add(mcrs_minecraft_client_camera::CameraPlugin)
            .add(mcrs_minecraft_gui_debug::DebugScreenPlugin {
                stats_interval: self.0.stats_interval(),
                always_time_passes: self.0.always_time_passes(),
            })
            .add(mcrs_minecraft_gui_debug::ChunkMapPlugin {
                visible: self.0.chunk_map(),
            })
            .add(mcrs_minecraft_gui_debug::LightLevelsPlugin::<
                mcrs_minecraft_client_camera::PlayerCamera,
            >::new(self.0.light_levels()))
            .add(mcrs_minecraft_client_sky::SkyPlugin {
                ready: vanilla::VanillaAssets::Ready,
            })
            .add(mcrs_minecraft_client_sky::FrozenClocksPlugin)
    }
}
