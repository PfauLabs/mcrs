use bevy::prelude::*;
use mcrs_minecraft_client_connection::{PlayConnection, PlayConnectionItem};
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_protocol::WritePacket;
use mcrs_minecraft_protocol::common::Pong;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundPing;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundPong;

pub(crate) fn add_observers(app: &mut App) {
    app.add_observer(on_ping);
}

fn on_ping(event: On<Received<ClientboundPing>>, mut connections: Query<PlayConnection>) {
    let (Some(ping), Some(mut connection)) = (
        event.packet(),
        connections
            .get_mut(event.entity)
            .ok()
            .and_then(PlayConnectionItem::writer),
    ) else {
        return;
    };
    connection.write_packet(&ServerboundPong(Pong { payload: ping.id }));
}
