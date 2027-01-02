use crate::ended::{Ended, cause_of, count_end};
use crate::{InboundPacketRate, InboundRateLimit, PreGame};
use bevy_ecs::prelude::Component;
use bevy_ecs::system::EntityCommands;
use bevy_ecs::world::{EntityWorldMut, World};
use mcrs_minecraft_engine_bus::DisconnectCause;
use mcrs_minecraft_engine_packet_events::Malformed;
use mcrs_minecraft_item_shape::{IdNames, NameIds, NoNames};
use mcrs_minecraft_item_shape_codec::write_text;
use mcrs_minecraft_network::{EndReason, FrameBuffers, Peer, RawConnection, ReceivedPacket};
use mcrs_minecraft_protocol::EncodedBody;
use mcrs_minecraft_protocol::login::ClientboundLoginDisconnect;
use mcrs_minecraft_protocol::{CompressionThreshold, ConnectionState};
use mcrs_minecraft_protocol::{configuration, game};
use mcrs_minecraft_protocol_translation::Transform;
use mcrs_minecraft_text::{RawText, Text};
use mcrs_minecraft_wire::Bounded;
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

pub fn compression_threshold(world: &mut World) -> CompressionThreshold {
    *world.get_resource_or_insert_with(|| CompressionThreshold::SERVER_DEFAULT)
}

impl ServerSideConnection {
    pub fn peer(&self) -> Peer {
        self.raw.peer()
    }

    pub fn kick<L: NameIds + IdNames>(
        &mut self,
        connection: EntityCommands,
        cause: DisconnectCause,
        reason: &Text,
        names: &L,
    ) {
        match self.raw.client_state() {
            Some(ConnectionState::Login) => self.write_login_disconnect(reason),
            Some(ConnectionState::Configuration | ConnectionState::Game) => {
                match write_text(reason, names, &mut Vec::new()) {
                    Ok(reason) => self.write_disconnect(&reason),
                    Err(error) => warn!("a disconnect reason did not encode: {error:#}"),
                }
            }
            Some(ConnectionState::Handshaking | ConnectionState::Status) | None => {}
        }
        self.end(connection, cause);
    }

    pub fn kick_written(
        &mut self,
        connection: EntityCommands,
        cause: DisconnectCause,
        reason: Option<&RawText<'_>>,
    ) {
        if let Some(reason) = reason {
            self.write_disconnect(reason);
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
                &InboundRateLimit::reason(),
                &NoNames,
            ),
            ReadStop::Ended(end) => self.close(connection, end),
        }
    }

    pub fn close(&self, connection: EntityCommands, end: EndReason) {
        warn!(conn = ?connection.id(), peer = %self.peer().nearest_addr(), "disconnecting client: {end}");
        self.end(connection, cause_of(end));
    }

    fn write_login_disconnect(&mut self, reason: &Text) {
        let reason = match serde_json::to_string(reason) {
            Ok(reason) => reason,
            Err(error) => {
                warn!("a disconnect reason has no JSON form: {error}");
                return;
            }
        };
        let packet = ClientboundLoginDisconnect {
            reason: Bounded(&reason),
        };
        if let Err(error) = self.raw.append(&packet, &mut ConnectionBuffers::default()) {
            warn!("a disconnect could not be sent: {error}");
        }
    }

    fn write_disconnect(&mut self, reason: &RawText<'_>) {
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
            &malformed.reason(),
            &NoNames,
        );
    }
}

fn release(mut connection: EntityWorldMut) {
    if let Some(ServerSideConnection { raw }) = connection.take() {
        raw.release();
    }
}
