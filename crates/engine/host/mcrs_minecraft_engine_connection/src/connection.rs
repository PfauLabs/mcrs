use crate::InboundPacketRate;
use bevy_ecs::prelude::Component;
use mcrs_minecraft_engine_packet_events::Malformed;
use mcrs_minecraft_network::{RawConnection, SendError};
use mcrs_minecraft_protocol::ConnectionState;
use mcrs_minecraft_protocol::login::ClientboundLoginDisconnect;
use mcrs_minecraft_protocol::{Bounded, Encode, Packet, WritePacket};
use mcrs_minecraft_protocol::{configuration, game};
use mcrs_minecraft_protocol_translation::Transform;
use mcrs_minecraft_text::Text;
use std::net::SocketAddr;
use tracing::warn;

#[derive(Component)]
#[require(InboundPacketRate)]
pub struct ServerSideConnection {
    pub raw: Box<RawConnection<Transform>>,
}

impl ServerSideConnection {
    pub fn remote_addr(&self) -> SocketAddr {
        self.raw.remote_addr
    }

    pub fn kick(&mut self, reason: Text) {
        let Some(state) = self.raw.client_state() else {
            return;
        };
        let written = match state {
            ConnectionState::Login => match serde_json::to_string(&reason) {
                Ok(reason) => self.raw.append(&ClientboundLoginDisconnect {
                    reason: Bounded(&reason),
                }),
                Err(error) => {
                    warn!("a disconnect reason has no JSON form: {error}");
                    return;
                }
            },
            ConnectionState::Configuration => self
                .raw
                .append(&configuration::ClientboundDisconnect { reason }),
            ConnectionState::Game => {
                self.raw.fence();
                self.raw.append(&game::ClientboundDisconnect { reason })
            }
            ConnectionState::Handshaking | ConnectionState::Status => return,
        };
        match written {
            Ok(()) => {
                self.raw.send_written();
            }
            Err(error) => warn!("a disconnect could not be sent: {error}"),
        }
    }

    pub fn reject(&mut self, malformed: &Malformed) {
        if let Some(line) = &malformed.log {
            warn!("{line}");
        }
        self.kick(malformed.reason());
    }
}

impl WritePacket for ServerSideConnection {
    type Error = SendError;

    fn write_packet_fallible<P>(&mut self, packet: &P) -> Result<(), SendError>
    where
        P: Encode + Packet,
    {
        self.raw.write_packet_fallible(packet)
    }
}

impl Drop for ServerSideConnection {
    fn drop(&mut self) {
        let _ = self.raw.flush();
    }
}
