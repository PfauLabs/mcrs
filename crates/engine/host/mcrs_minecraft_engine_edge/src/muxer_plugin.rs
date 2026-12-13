use bevy_app::{App, Plugin, Update};
use bevy_ecs::prelude::{Changed, Populated, Query, ResMut};
use bevy_ecs::schedule::IntoScheduleConfigs;
use mcrs_minecraft_engine_bridge::{
    BridgePlugin, HostAnchorRef, Latency, OutboundFlush, dispatch_encode,
};
use mcrs_minecraft_engine_host::HostNoticeSystems;
use mcrs_minecraft_engine_session::{PlayerSessionCounter, Session, SessionAnchors};
use mcrs_minecraft_network::metrics::PacketDispatcher;

use crate::backlog;
use crate::game_packets;
use crate::muxer_link::{self, MuxerLink};

pub struct MuxerPlugin;

impl Plugin for MuxerPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(BridgePlugin);
        app.init_resource::<PlayerSessionCounter>();
        app.init_resource::<SessionAnchors>();
        app.add_observer(muxer_link::acknowledge_batch);
        app.world_mut()
            .get_resource_or_insert_with(PacketDispatcher::serverbound)
            .set_play(game_packets::GAME_SERVERBOUND);
        app.add_systems(
            OutboundFlush,
            backlog::forward_backlog.after(dispatch_encode),
        );
        app.add_systems(
            Update,
            forward_latency.after(HostNoticeSystems::OnlineCount),
        );
    }
}

fn forward_latency(
    connections: Populated<(&Latency, &HostAnchorRef), Changed<Latency>>,
    sessions: Query<&Session>,
    muxer: Option<ResMut<MuxerLink>>,
) {
    let Some(mut muxer) = muxer else {
        return;
    };
    for (&Latency(latency), &HostAnchorRef(anchor)) in &connections {
        if let Ok(&Session(session)) = sessions.get(anchor) {
            muxer.send_latency(session, latency);
        }
    }
}
