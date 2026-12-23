use bevy::app::PluginGroupBuilder;
use bevy::prelude::*;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_client_chat::ClientChatPlugin;
use mcrs_minecraft_client_column_cache::ColumnCachePlugin;
use mcrs_minecraft_client_connection::{
    ClientAccount, ClientNetworkPlugin, ClientNetworkSystems, JoinRequest,
};
use mcrs_minecraft_client_entity::{ClientEntityMotion, ClientEntityPlugin};
use mcrs_minecraft_client_local_player::block_breaking::BlockBreakingPlugin;
use mcrs_minecraft_client_local_player::local_player_plugin::LocalPlayerPlugin;
use mcrs_minecraft_client_mob_effect::ClientMobEffectPlugin;
use mcrs_minecraft_client_player::{ClientPlayerPlugin, TICKS_PER_SECOND};
use mcrs_minecraft_client_session::{ClientRegistriesPlugin, GAME_CLIENTBOUND};
use mcrs_minecraft_client_world::GuiTickPlugin;
use mcrs_minecraft_client_world::client_world_plugin::ClientWorldPlugin;
use mcrs_minecraft_client_world::frame_target::FrameTargetSystems;
use mcrs_minecraft_client_world::hotbar_sync::HotbarSyncPlugin;
use mcrs_minecraft_client_world_time::WorldTimePlugin;
use mcrs_minecraft_inventory_predict::InventoryPredictPlugin;

pub struct ClientCorePlugins {
    pub join: Option<JoinRequest>,
    pub account: Option<ClientAccount>,
}

impl PluginGroup for ClientCorePlugins {
    fn build(self) -> PluginGroupBuilder {
        PluginGroupBuilder::start::<Self>()
            .add(ClientNetworkPlugin {
                holds_vanilla_pack: true,
                play: Some(GAME_CLIENTBOUND),
                account: self.account,
            })
            .add(ClientRegistriesPlugin::default())
            .add(WorldTimePlugin)
            .add(ClientPlayerPlugin)
            .add(InventoryPredictPlugin)
            .add(ColumnCachePlugin::default())
            .add(ClientEntityPlugin)
            .add(ClientMobEffectPlugin)
            .add(GuiTickPlugin)
            .add(ClientChatPlugin {
                command_history: None,
            })
            .add(LocalPlayerPlugin)
            .add(ClientWorldPlugin)
            .add(BlockBreakingPlugin)
            .add(HotbarSyncPlugin)
            .add(ClientTickPlugin { join: self.join })
    }
}

struct ClientTickPlugin {
    join: Option<JoinRequest>,
}

impl Plugin for ClientTickPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Time::<Fixed>::from_hz(TICKS_PER_SECOND))
            .configure_sets(PostUpdate, ClientEntityMotion.before(FrameTargetSystems));
        if let Some(join) = self.join.clone() {
            app.add_systems(
                Update,
                (move |mut requests: MessageWriter<JoinRequest>| {
                    requests.write(join.clone());
                })
                .before(ClientNetworkSystems::Receive)
                .run_if(resource_added::<Blocks>),
            );
        }
    }
}
