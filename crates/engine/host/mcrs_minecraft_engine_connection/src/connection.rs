use crate::InboundPacketRate;
use bevy_ecs::prelude::Component;
use mcrs_minecraft_engine_packet_events::Malformed;
use mcrs_minecraft_network::RawConnection;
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

    pub fn disconnect(&mut self, state: ConnectionState, reason: Text) -> anyhow::Result<()> {
        if self.raw.awaits_login_acknowledgement() {
            return Ok(());
        }
        match state {
            ConnectionState::Login => {
                let reason = serde_json::to_string(&reason)?;
                self.raw.append(&ClientboundLoginDisconnect {
                    reason: Bounded(&reason),
                })?;
            }
            ConnectionState::Configuration => self
                .raw
                .append(&configuration::ClientboundDisconnect { reason })?,
            ConnectionState::Game => {
                self.raw.fence();
                self.raw.append(&game::ClientboundDisconnect { reason })?;
            }
            ConnectionState::Handshaking | ConnectionState::Status => return Ok(()),
        }
        self.raw.send_written();
        Ok(())
    }

    pub fn kick(&mut self, state: ConnectionState, reason: Text) {
        if let Err(error) = self.disconnect(state, reason) {
            warn!("a disconnect could not be encoded: {error:#}");
        }
    }

    pub fn reject(&mut self, state: ConnectionState, malformed: &Malformed) {
        if let Some(line) = &malformed.log {
            warn!("{line}");
        }
        self.kick(state, malformed.reason());
    }
}

impl WritePacket for ServerSideConnection {
    fn write_packet_fallible<P>(&mut self, packet: &P) -> anyhow::Result<()>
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
