use bevy_ecs::entity::Entity;
use bevy_ecs::message::Message;
use bevy_ecs::prelude::{Commands, On};
use bevy_ecs::world::World;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_lang::Language;
use mcrs_minecraft_network::PacketIoError;
use mcrs_minecraft_protocol::Packet;
use mcrs_minecraft_protocol::game::ClientboundDisconnect;
use mcrs_minecraft_text::Text;
use std::fmt;
use tracing::{error, info};

#[derive(Message, Clone, Debug)]
pub struct ConnectionEnded {
    pub reason: ConnectionEnd,
}

#[non_exhaustive]
#[derive(Clone, Debug)]
pub enum ConnectionEnd {
    Left,
    Kicked(Text),
    JoinFailed(Text),
    Lost(String),
    PacketError { packet: &'static str, cause: String },
}

impl fmt::Display for ConnectionEnd {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ConnectionEnd::Left => f.write_str("the client left the server"),
            ConnectionEnd::Kicked(reason) => write!(
                f,
                "the server disconnected you: {}",
                mcrs_minecraft_text_flatten::plain_text(&Language::default(), reason)
            ),
            ConnectionEnd::JoinFailed(cause) => write!(
                f,
                "the connection failed: {}",
                mcrs_minecraft_text_flatten::plain_text(&Language::default(), cause)
            ),
            ConnectionEnd::Lost(cause) => f.write_str(cause),
            ConnectionEnd::PacketError { packet, cause } => {
                write!(
                    f,
                    "the server sent a {packet} the client cannot handle: {cause}"
                )
            }
        }
    }
}

pub fn close_connection_later(mut commands: Commands, connection: Entity, reason: ConnectionEnd) {
    commands.queue(move |world: &mut World| {
        if world.despawn(connection) {
            if let ConnectionEnd::Left = reason {
                info!("{reason}");
            } else {
                error!("{reason}");
            }
            world.write_message(ConnectionEnded { reason });
        }
    });
}

pub fn refuse_packet(commands: Commands, connection: Entity, packet: &'static str, cause: String) {
    close_connection_later(
        commands,
        connection,
        ConnectionEnd::PacketError { packet, cause },
    );
}

pub(crate) fn configuration_end(error: PacketIoError) -> ConnectionEnd {
    match error {
        PacketIoError::Io(error) => ConnectionEnd::Lost(error.to_string()),
        error => ConnectionEnd::PacketError {
            packet: "configuration packet",
            cause: error.to_string(),
        },
    }
}

pub(crate) fn on_disconnect(
    event: On<Received<ClientboundDisconnect<'static>>>,
    mut commands: Commands,
) {
    let Some(disconnect) = event.packet() else {
        return;
    };
    let end = match disconnect.reason.to_text() {
        Ok(reason) => ConnectionEnd::Kicked(reason),
        Err(error) => ConnectionEnd::PacketError {
            packet: ClientboundDisconnect::NAME,
            cause: error.to_string(),
        },
    };
    close_connection_later(commands.reborrow(), event.entity, end);
}
