use std::path::PathBuf;
use std::time::Duration;

use bevy::app::ScheduleRunnerPlugin;
use bevy::app::TaskPoolPlugin;
use bevy::asset::io::AssetSourceId;
use bevy::log::LogPlugin;
use bevy::prelude::*;
use mcrs_minecraft_assets::packs::PackRoots;
use mcrs_minecraft_client_connection::{ClientAccount, JoinRequest, accept_code_of_conduct};
use mcrs_minecraft_client_session::{ClientRegistriesPlugin, RequestedViewDistance, asset_source};
use mcrs_minecraft_datapack::DirectoryPacks;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_protocol::configuration::ClientboundCodeOfConduct;

use crate::ClientCorePlugins;

const FRAME: Duration = Duration::from_millis(10);

pub struct HeadlessClientPlugin {
    pub packs: PackRoots,
    pub join: JoinRequest,
    pub account: Option<ClientAccount>,
}

impl Plugin for HeadlessClientPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            TaskPoolPlugin::default(),
            bevy::time::TimePlugin,
            ScheduleRunnerPlugin::run_loop(FRAME),
            LogPlugin::default(),
        ))
        .register_asset_source(AssetSourceId::Default, asset_source(&self.packs))
        .add_plugins((
            AssetPlugin {
                file_path: self.packs.assets.clone(),
                watch_for_changes_override: Some(false),
                ..default()
            },
            ClientCorePlugins {
                join: Some(self.join.clone()),
                account: self.account.clone(),
            }
            .set(ClientRegistriesPlugin {
                local_corpus: Some(DirectoryPacks::new(
                    PathBuf::from(&self.packs.assets),
                    self.packs.vanilla.clone(),
                )),
                defer_definitions: false,
            }),
        ))
        .insert_resource(RequestedViewDistance(self.join.view_distance))
        .add_observer(on_code_of_conduct);
    }
}

fn on_code_of_conduct(event: On<Received<ClientboundCodeOfConduct<'static>>>, commands: Commands) {
    if let Some(conduct) = event.packet() {
        info!(
            "accepting the code of conduct of the server: {}",
            conduct.text
        );
        accept_code_of_conduct(commands, event.entity);
    }
}
