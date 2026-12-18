use bevy::app::PluginGroupBuilder;
use bevy::prelude::*;

use crate::{config, hand_keys_plugin, input, options, vanilla};

pub struct ClientPlugins(pub config::Knobs);

impl PluginGroup for ClientPlugins {
    fn build(self) -> PluginGroupBuilder {
        PluginGroupBuilder::start::<Self>()
            .add(vanilla::VanillaAssetsPlugin)
            .add(input::ClientInputPlugin)
            .add(hand_keys_plugin::HandKeysPlugin)
            .add(options::ClientOptionsPlugin {
                options: self.0.options(),
                stored: self.0.stored_options(),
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
            .add(mcrs_minecraft_render_weather::WeatherRenderPlugin)
            .add(mcrs_minecraft_client_audio::ClientAudioPlugin)
            .add(mcrs_minecraft_client_sky::FrozenClocksPlugin)
    }
}
