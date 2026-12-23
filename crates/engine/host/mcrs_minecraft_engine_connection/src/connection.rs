use crate::{BridgeTelemetry, InboundPacketRate, InboundRateLimit};
use bevy_ecs::prelude::Component;
use bevy_ecs::system::EntityCommands;
use mcrs_minecraft_engine_packet_events::Malformed;
use mcrs_minecraft_network::{EndReason, FrameBuffers, RawConnection, ReceivedPacket};
use mcrs_minecraft_protocol::Bounded;
use mcrs_minecraft_protocol::ConnectionState;
use mcrs_minecraft_protocol::login::ClientboundLoginDisconnect;
use mcrs_minecraft_protocol::{configuration, game};
use mcrs_minecraft_protocol_translation::Transform;
use mcrs_minecraft_text::Text;
use std::net::SocketAddr;
use tracing::warn;

pub type ConnectionBuffers = FrameBuffers<Transform>;

#[derive(Component)]
#[require(InboundPacketRate)]
pub struct ServerSideConnection {
    pub raw: Box<RawConnection<Transform>>,
}

impl ServerSideConnection {
    pub fn remote_addr(&self) -> SocketAddr {
        self.raw.remote_addr
    }

    pub fn kick(&mut self, mut connection: EntityCommands, reason: Text) {
        self.write_disconnect(reason);
        connection.try_despawn();
    }

    pub fn receive(
        &mut self,
        connection: EntityCommands,
        rate: &mut InboundPacketRate,
        limit: InboundRateLimit,
        telemetry: &mut BridgeTelemetry,
    ) -> Option<ReceivedPacket> {
        match self.raw.try_recv() {
            Ok(Some(packet)) if rate.count(packet.timestamp, limit) => Some(packet),
            Ok(Some(_)) => {
                self.kick(connection, InboundRateLimit::reason());
                telemetry.kick_flood_total += 1;
                None
            }
            Ok(None) => None,
            Err(end) => {
                self.close(connection, end, telemetry);
                None
            }
        }
    }

    pub fn close(
        &self,
        mut connection: EntityCommands,
        end: EndReason,
        telemetry: &mut BridgeTelemetry,
    ) {
        warn!(conn = ?connection.id(), peer = %self.remote_addr(), "disconnecting client: {end}");
        let ended = if end.socket_lost() {
            &mut telemetry.socket_lost_total
        } else {
            &mut telemetry.session_ended_total
        };
        *ended = ended.saturating_add(1);
        connection.try_despawn();
    }

    fn write_disconnect(&mut self, reason: Text) {
        let Some(state) = self.raw.client_state() else {
            return;
        };
        let mut buffers = ConnectionBuffers::default();
        let written = match state {
            ConnectionState::Login => match serde_json::to_string(&reason) {
                Ok(reason) => self.raw.append(
                    &ClientboundLoginDisconnect {
                        reason: Bounded(&reason),
                    },
                    &mut buffers,
                ),
                Err(error) => {
                    warn!("a disconnect reason has no JSON form: {error}");
                    return;
                }
            },
            ConnectionState::Configuration => self.raw.append(
                &configuration::ClientboundDisconnect { reason },
                &mut buffers,
            ),
            ConnectionState::Game => {
                self.raw.fence();
                self.raw
                    .append(&game::ClientboundDisconnect { reason }, &mut buffers)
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

    pub fn reject(&mut self, connection: EntityCommands, malformed: &Malformed) {
        if let Some(line) = &malformed.log {
            warn!("{line}");
        }
        self.kick(connection, malformed.reason());
    }
}
