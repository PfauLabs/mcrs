use crate::ended::{Ended, cause_of, count_end};
use crate::{InboundPacketRate, InboundRateLimit, PreGame};
use bevy_ecs::prelude::Component;
use bevy_ecs::system::EntityCommands;
use bevy_ecs::world::EntityWorldMut;
use mcrs_minecraft_engine_bus::DisconnectCause;
use mcrs_minecraft_engine_packet_events::Malformed;
use mcrs_minecraft_network::{EndReason, FrameBuffers, Peer, RawConnection, ReceivedPacket};
use mcrs_minecraft_protocol::ConnectionState;
use mcrs_minecraft_protocol::login::ClientboundLoginDisconnect;
use mcrs_minecraft_protocol::{Bounded, EncodedBody};
use mcrs_minecraft_protocol::{configuration, game};
use mcrs_minecraft_protocol_translation::Transform;
use mcrs_minecraft_text::{RawText, Text};
use tracing::warn;

pub type ConnectionBuffers = FrameBuffers<Transform>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadStop {
    Flood,
    Ended(EndReason),
}

#[derive(Component)]
#[require(InboundPacketRate, PreGame)]
#[component(on_remove = count_end)]
pub struct ServerSideConnection {
    pub raw: Box<RawConnection<Transform>>,
}

impl ServerSideConnection {
    pub fn peer(&self) -> Peer {
        self.raw.peer()
    }

    pub fn kick(&mut self, connection: EntityCommands, cause: DisconnectCause, reason: Text) {
        self.write_disconnect(reason);
        self.end(connection, cause);
    }

    pub fn kick_written(
        &mut self,
        connection: EntityCommands,
        cause: DisconnectCause,
        reason: Option<&RawText<'_>>,
    ) {
        if let Some(reason) = reason {
            self.write_raw_disconnect(reason);
        }
        self.end(connection, cause);
    }

    pub fn end(&self, mut connection: EntityCommands, cause: DisconnectCause) {
        connection
            .try_insert_if_new(Ended(cause))
            .queue_silenced(release)
            .try_despawn();
    }

    pub(crate) fn receive(
        &mut self,
        connection: EntityCommands,
        rate: &mut InboundPacketRate,
        limit: InboundRateLimit,
    ) -> Option<ReceivedPacket> {
        match self.read(rate, limit) {
            Ok(packet) => packet,
            Err(stop) => {
                self.stop(connection, stop);
                None
            }
        }
    }

    pub fn read(
        &mut self,
        rate: &mut InboundPacketRate,
        limit: InboundRateLimit,
    ) -> Result<Option<ReceivedPacket>, ReadStop> {
        match self.raw.try_recv() {
            Ok(Some(packet)) if !rate.count(packet.timestamp, limit) => Err(ReadStop::Flood),
            Ok(packet) => Ok(packet),
            Err(end) => Err(ReadStop::Ended(end)),
        }
    }

    pub fn stop(&mut self, connection: EntityCommands, stop: ReadStop) {
        match stop {
            ReadStop::Flood => self.kick(
                connection,
                DisconnectCause::Flood,
                InboundRateLimit::reason(),
            ),
            ReadStop::Ended(end) => self.close(connection, end),
        }
    }

    pub fn close(&self, connection: EntityCommands, end: EndReason) {
        warn!(conn = ?connection.id(), peer = %self.peer().nearest_addr(), "disconnecting client: {end}");
        self.end(connection, cause_of(end));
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
        if let Err(error) = written {
            warn!("a disconnect could not be sent: {error}");
        }
    }

    fn write_raw_disconnect(&mut self, reason: &RawText<'_>) {
        let body = reason.as_bytes();
        let mut buffers = ConnectionBuffers::default();
        let written = match self.raw.client_state() {
            Some(ConnectionState::Configuration) => self.raw.append(
                &EncodedBody::<configuration::ClientboundDisconnect>::new(body),
                &mut buffers,
            ),
            Some(ConnectionState::Game) => {
                self.raw.fence();
                self.raw.append(
                    &EncodedBody::<game::ClientboundDisconnect>::new(body),
                    &mut buffers,
                )
            }
            Some(
                ConnectionState::Handshaking | ConnectionState::Status | ConnectionState::Login,
            )
            | None => return,
        };
        if let Err(error) = written {
            warn!("a disconnect could not be sent: {error}");
        }
    }

    pub fn reject(&mut self, connection: EntityCommands, malformed: &Malformed) {
        if let Some(line) = &malformed.log {
            warn!("{line}");
        }
        self.kick(
            connection,
            DisconnectCause::MalformedPacket,
            malformed.reason(),
        );
    }
}

fn release(mut connection: EntityWorldMut) {
    if let Some(ServerSideConnection { raw }) = connection.take() {
        raw.release();
    }
}
