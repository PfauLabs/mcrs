use bevy_app::{App, Plugin};
use bevy_ecs::schedule::IntoScheduleConfigs;
use mcrs_engine_crowd::Limits;
use mcrs_minecraft_engine_bridge::{BridgePlugin, OutboundFlush, dispatch_encode};
use mcrs_minecraft_engine_packet_events::Triggers;
use mcrs_minecraft_engine_packet_events::{PacketDispatcher, PlayTable};
use mcrs_minecraft_engine_session::{PlayerSessionCounter, SessionAnchors};
use mcrs_minecraft_protocol_serverbound::table::game_serverbound;

use crate::backlog;
use crate::muxer_link;
use crate::tab_list_plugin::TabListPlugin;

pub const GAME_SERVERBOUND: PlayTable = PlayTable::new(
    &game_serverbound::TABLE,
    game_serverbound::visit::<Triggers>,
);

#[derive(Clone, Copy, Debug, Default)]
pub struct MuxerPlugin {
    pub limits: Option<Limits>,
}

impl Plugin for MuxerPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(BridgePlugin);
        if let Some(limits) = self.limits {
            app.insert_resource(limits);
        }
        app.init_resource::<PlayerSessionCounter>();
        app.init_resource::<SessionAnchors>();
        app.add_plugins(TabListPlugin);
        app.add_observer(muxer_link::acknowledge_batch);
        app.world_mut()
            .get_resource_or_insert_with(PacketDispatcher::serverbound)
            .set_play(GAME_SERVERBOUND);
        app.add_systems(
            OutboundFlush,
            backlog::forward_backlog.after(dispatch_encode),
        );
    }
}
