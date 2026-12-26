use crate::connection_end::{ConnectionEnd, close_connection_later};
use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::prelude::{Commands, On, Query};
use bevy_ecs::query::QueryData;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::Populated;
use bytes::Bytes;
use mcrs_minecraft_engine_packet_events::{PacketDispatcher, PlayTable};
use mcrs_minecraft_engine_packet_events::{Received, Trigger};
use mcrs_minecraft_network::{RawConnection, SendError};
use mcrs_minecraft_protocol::ConnectionState;
use mcrs_minecraft_protocol::common::KeepAlive;
use mcrs_minecraft_protocol::game::ServerboundKeepAlive as ServerboundGameKeepAlive;
use mcrs_minecraft_protocol::game::{
    ClientboundBundleDelimiter, ClientboundKeepAlive as GameKeepAlive,
};
use mcrs_minecraft_protocol::table::Row;
use mcrs_minecraft_protocol::{Encode, Packet, WritePacket};
use tracing::warn;

#[derive(Component)]
pub struct ClientConnection {
    pub(crate) raw: Box<RawConnection>,
    dispatcher: PacketDispatcher,
    bundle: Option<Vec<(Option<Trigger>, Bytes)>>,
    ended: Option<ConnectionState>,
}

impl ClientConnection {
    pub(crate) fn new(
        raw: RawConnection,
        ended: Option<ConnectionState>,
        dispatcher: PacketDispatcher,
    ) -> Self {
        Self {
            raw: Box::new(raw),
            dispatcher,
            bundle: None,
            ended,
        }
    }
}

pub(crate) fn client_dispatcher(
    play: Option<&ClientPlayTable>,
    deferred: Option<&DeferredRows>,
) -> PacketDispatcher {
    let mut dispatcher = PacketDispatcher::clientbound();
    if let Some(play) = play {
        dispatcher.set_play(play.0);
    }
    deferred
        .into_iter()
        .flat_map(|deferred| &deferred.0)
        .fold(dispatcher, |dispatcher, defer| defer(dispatcher))
}

#[derive(Resource)]
pub(crate) struct ClientPlayTable(pub(crate) PlayTable);

#[derive(Resource, Default)]
pub struct DeferredRows(Vec<fn(PacketDispatcher) -> PacketDispatcher>);

impl DeferredRows {
    pub fn defer<R: Row>(&mut self) {
        self.0.push(PacketDispatcher::defer::<R>);
    }
}

#[derive(QueryData)]
#[query_data(mutable)]
pub struct PlayConnection {
    connection: &'static mut ClientConnection,
    state: &'static ConnectionState,
}

impl<'w> PlayConnectionItem<'w, '_> {
    #[must_use]
    pub fn writer(self) -> Option<PlayWriter<'w>> {
        (*self.state == ConnectionState::Game)
            .then(|| PlayWriter(&mut self.connection.into_inner().raw))
    }
}

pub struct PlayWriter<'w>(&'w mut RawConnection);

impl WritePacket for PlayWriter<'_> {
    type Error = SendError;

    fn write_packet_fallible<P>(&mut self, packet: &P) -> Result<(), SendError>
    where
        P: Encode + Packet,
    {
        const {
            assert!(
                matches!(P::STATE, ConnectionState::Game),
                "only a packet of the play state goes through the play writer"
            );
        }
        self.0.write_packet_fallible(packet)
    }
}

const MAX_BUNDLE_PACKETS: usize = 4096;

#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::alloc_in_tick,
        reason = "the allocations happen only on a bundle start, on a malformed packet or when the connection ends"
    )
)]
#[cfg_attr(mcrs_lint, mcrs::alloc_sites(16))]
pub(crate) fn receive_packets(
    mut connections: Populated<(Entity, &mut ClientConnection, &ConnectionState)>,
    mut commands: Commands,
) {
    for (entity, mut connection, &state) in connections.iter_mut() {
        let connection = &mut *connection;
        match connection.ended {
            Some(ended) if ended == state => {
                if connection.raw.reader_end().is_some() {
                    close_connection_later(
                        commands.reborrow(),
                        entity,
                        ConnectionEnd::Lost("the server closed the connection".into()),
                    );
                }
                continue;
            }
            Some(_) => connection.ended = None,
            None => {}
        }
        loop {
            let packet = match connection.raw.try_recv() {
                Ok(Some(packet)) => packet,
                Ok(None) => break,
                Err(_) => {
                    close_connection_later(
                        commands.reborrow(),
                        entity,
                        ConnectionEnd::Lost("the server closed the connection".into()),
                    );
                    break;
                }
            };
            let trigger = match connection.dispatcher.dispatch_for(
                connection.raw.profile(),
                state,
                packet.id,
                &packet.payload,
            ) {
                Ok(trigger) => trigger,
                Err(malformed) => {
                    if let Some(line) = &malformed.log {
                        warn!("{line}");
                    }
                    close_connection_later(
                        commands.reborrow(),
                        entity,
                        ConnectionEnd::Lost(format!("Internal Exception: {}", malformed.cause)),
                    );
                    break;
                }
            };
            if state == ConnectionState::Game && packet.id == ClientboundBundleDelimiter::ID {
                match connection.bundle.take() {
                    None => connection.bundle = Some(Vec::new()),
                    Some(bundle) => raise_bundle(commands.reborrow(), entity, bundle),
                }
                continue;
            }
            let ends_state = connection.dispatcher.ends_state(state, packet.id);
            match &mut connection.bundle {
                Some(_) if ends_state => {
                    close_connection_later(
                        commands.reborrow(),
                        entity,
                        ConnectionEnd::Lost("Terminal message received in bundle".into()),
                    );
                    break;
                }
                Some(bundle) if bundle.len() >= MAX_BUNDLE_PACKETS => {
                    close_connection_later(
                        commands.reborrow(),
                        entity,
                        ConnectionEnd::Lost("Too many packets in a bundle".into()),
                    );
                    break;
                }
                Some(bundle) => bundle.push((trigger, packet.payload)),
                None => {
                    if let Some(trigger) = trigger {
                        trigger.raise(commands.reborrow(), entity, packet.payload);
                    }
                }
            }
            if ends_state {
                connection.ended = Some(state);
                break;
            }
        }
    }
}

fn raise_bundle(
    mut commands: Commands<'_, '_>,
    entity: Entity,
    bundle: Vec<(Option<Trigger>, Bytes)>,
) {
    for (trigger, data) in bundle {
        if let Some(trigger) = trigger {
            trigger.raise(commands.reborrow(), entity, data);
        }
    }
}

#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::alloc_in_tick,
        reason = "the reason string exists only when the connection to the server fails"
    )
)]
#[cfg_attr(mcrs_lint, mcrs::alloc_sites(1))]
pub(crate) fn flush(
    mut connections: Populated<(Entity, &mut ClientConnection)>,
    mut commands: Commands,
) {
    for (entity, mut connection) in connections.iter_mut() {
        if let Err(e) = connection.raw.flush() {
            warn!("failed to send to the server: {e}");
        }
        if connection.raw.end().is_some() {
            close_connection_later(
                commands.reborrow(),
                entity,
                ConnectionEnd::Lost("the connection to the server failed".into()),
            );
        }
    }
}

pub(crate) fn on_keep_alive(
    event: On<Received<GameKeepAlive>>,
    mut connections: Query<PlayConnection>,
) {
    let (Some(keep_alive), Some(mut connection)) = (
        event.packet(),
        connections
            .get_mut(event.entity)
            .ok()
            .and_then(PlayConnectionItem::writer),
    ) else {
        return;
    };
    connection.write_packet(&ServerboundGameKeepAlive(KeepAlive {
        payload: keep_alive.0.payload,
    }));
}
