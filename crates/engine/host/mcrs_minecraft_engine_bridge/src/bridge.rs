use bevy_ecs::schedule::ScheduleLabel;

use bevy_ecs::entity::Entity;
use bevy_ecs::lifecycle::Add;
use bevy_ecs::message::Messages;
use bevy_ecs::observer::On;
use bevy_ecs::prelude::Commands;
use bevy_ecs::query::With;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::{Local, Populated, Query, Res, ResMut};
use bevy_ecs::world::World;

#[derive(ScheduleLabel, Debug, Clone, PartialEq, Eq, Hash)]
pub struct OutboundFlush;

pub type BridgeFrames = SharedFrames<Transform>;

#[derive(Resource, Default)]
pub struct PendingConnections {
    connections: Vec<Entity>,
    visiting: Vec<Entity>,
}

#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::exclusive_system,
        reason = "runs the outbound flush schedule, which needs the whole world"
    )
)]
#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::ungated_system,
        reason = "the flush schedule must run at the end of every fixed tick, because its own systems decide what to write"
    )
)]
pub fn run_outbound_flush(world: &mut World) {
    world.run_schedule(OutboundFlush);
}

pub fn run_pending_flush(world: &mut World) {
    if !world.contains_resource::<PendingConnections>() {
        return;
    }
    if let Err(error) = world.run_system_cached(bridge_outbound) {
        warn!("the outbound packets were not bridged: {error}");
    }
    if let Err(error) = world.run_system_cached(dispatch_pending) {
        warn!("the pending connections were not written: {error}");
    }
}

use bytes::Bytes;
use mcrs_minecraft_engine_bus::DisconnectCause;
use mcrs_minecraft_engine_connection::{BridgeTelemetry, PacketKind};
use mcrs_minecraft_engine_connection::{ConnectionBuffers, NetworkRuntime, ServerSideConnection};
use mcrs_minecraft_engine_connection::{InboundPacketRate, InboundRateLimit};
use mcrs_minecraft_engine_packet_events::{Malformed, PacketDispatcher};
use mcrs_minecraft_network::{Instant, RawConnection, SharedAppend, SharedFrames, WriterWakes};
use mcrs_minecraft_protocol::ConnectionState;
use mcrs_minecraft_protocol::common::{
    ClientboundPayload, ClientboundRawPayload, MAX_CLIENTBOUND_PAYLOAD,
};
use mcrs_minecraft_protocol::frame::PacketLife;
use mcrs_minecraft_protocol::{Bounded, Encode, ErrorKind, Packet, RawBytes, WritePacket};
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundCustomPayload, ClientboundPing, ClientboundPlayerChat, ClientboundPlayerInfoUpdate,
};
use mcrs_minecraft_protocol_clientbound::player_list::{PlayerListActions, PlayerListEntry};
use mcrs_minecraft_protocol_translation::Transform;
use mcrs_minecraft_text::Text;
use std::borrow::Cow;
use std::mem;
use tracing::{debug, trace, warn};

use crate::bridge_queue::{
    EncodedPacket, OutboundQueue, QueuedPacket, payload_changes_prediction, payload_kind,
};
use crate::dim_inputs::DimInputs;
use crate::player_chat_index::encode_body;
use crate::probes::Probes;
use crate::session::{HostAnchorRef, SessionConnection};
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, PacketPayload, PacketTarget};
use mcrs_minecraft_engine_session::{Place, Session, SessionAnchors, SessionPlacement};
use mcrs_minecraft_engine_shared::InboundPlayerPacket;
use mcrs_minecraft_move_validate::{Action, PingLimits, PlayPings, Report, Verdict};

const PACKETS_PER_PASS: usize = 256;

pub fn attach_outbound_queue(
    add: On<Add<ServerSideConnection>>,
    limits: Option<Res<PingLimits>>,
    mut commands: Commands,
) {
    let probes = Probes::new(PlayPings::new(
        limits.as_deref().copied().unwrap_or_default(),
    ));
    commands
        .entity(add.entity)
        .try_insert((OutboundQueue::default(), probes));
}

#[derive(Default)]
pub struct OutboundScratch {
    recipients: Vec<Entity>,
    buffer: PacketBuffer,
}

fn in_play(placement: &SessionPlacement, state: Option<&ConnectionState>) -> bool {
    placement.place().attached().is_some() && state == Some(&ConnectionState::Game)
}

type PlacedSessions<'w, 's> = Query<
    'w,
    's,
    (
        &'static mut SessionPlacement,
        Option<&'static SessionConnection>,
    ),
    With<Session>,
>;

pub fn bridge_outbound(
    mut messages: ResMut<Messages<OutboundPlayerPacket>>,
    anchors: Res<SessionAnchors>,
    mut sessions: PlacedSessions,
    states: Query<&ConnectionState>,
    mut queues: Query<&mut OutboundQueue>,
    mut connections: Query<&mut ServerSideConnection>,
    mut commands: Commands,
    mut telemetry: ResMut<BridgeTelemetry>,
    mut pending: ResMut<PendingConnections>,
    mut scratch: Local<OutboundScratch>,
) {
    let OutboundScratch { recipients, buffer } = &mut *scratch;
    for msg in messages.drain() {
        telemetry.outbound_messages_consumed_total += 1;
        recipients.clear();
        attach_and_resolve(
            &msg,
            &anchors,
            sessions.reborrow(),
            &states,
            recipients,
            &mut telemetry,
        );
        if let PacketPayload::Disconnect { cause, reason } = msg.data {
            for &recipient in recipients.iter() {
                if let Ok(mut connection) = connections.get_mut(recipient) {
                    connection.kick(commands.entity(recipient), cause, reason.clone());
                }
            }
            continue;
        }
        let Some((&last, rest)) = recipients.split_last() else {
            continue;
        };
        let packet = match msg.data {
            payload if rest.is_empty() => Ok(QueuedPacket::from(payload)),
            payload => encode_once(buffer, payload, &mut telemetry),
        };
        let packet = match packet {
            Ok(packet) => packet,
            Err(error) => {
                warn!("an outbound packet did not encode: {error:#}");
                continue;
            }
        };
        for &connection in rest {
            push_to_connection(
                queues.reborrow(),
                &mut telemetry,
                &mut pending,
                connection,
                packet.clone(),
            );
        }
        push_to_connection(
            queues.reborrow(),
            &mut telemetry,
            &mut pending,
            last,
            packet,
        );
    }
}

fn attach_and_resolve(
    msg: &OutboundPlayerPacket,
    anchors: &SessionAnchors,
    mut sessions: PlacedSessions,
    states: &Query<&ConnectionState>,
    recipients: &mut Vec<Entity>,
    telemetry: &mut BridgeTelemetry,
) {
    let takes_broadcasts = |placement: &SessionPlacement,
                            connection: Option<&SessionConnection>| {
        connection.is_none_or(|connection| in_play(placement, states.get(connection.entity()).ok()))
    };
    let mut add = |connection: Option<&SessionConnection>| match connection {
        Some(connection) => recipients.push(connection.entity()),
        None => telemetry.outbound_undelivered_total += 1,
    };
    match &msg.target {
        PacketTarget::SinglePlayer(target) => {
            let Some(anchor) = anchors.get(*target) else {
                return;
            };
            let Ok((mut placement, connection)) = sessions.get_mut(anchor) else {
                return;
            };
            let delivers = match (&msg.data, msg.epoch) {
                (PacketPayload::Disconnect { .. }, _) => true,
                (_, Some(epoch)) => epoch == placement.epoch(),
                (_, None) => takes_broadcasts(&placement, connection),
            };
            if delivers {
                if let (PacketPayload::PlayerLogin(_), Place::Joining(dim)) =
                    (&msg.data, placement.place())
                {
                    placement.set(Place::InDim(dim));
                }
                add(connection);
            } else {
                telemetry.outbound_undelivered_total += 1;
                debug!(
                    session = ?target,
                    place = ?placement.place(),
                    epoch = ?msg.epoch,
                    "a packet for one player was dropped"
                );
            }
        }
        PacketTarget::AllInDim(dim_entity) => {
            for (placement, connection) in &sessions {
                if placement.place().attached() == Some(*dim_entity)
                    && takes_broadcasts(placement, connection)
                {
                    add(connection);
                }
            }
        }
        PacketTarget::AllPlayers => {
            for (placement, connection) in &sessions {
                if takes_broadcasts(placement, connection) {
                    add(connection);
                }
            }
        }
        PacketTarget::PlayerSet(set) => {
            for &target in set {
                if let Some(anchor) = anchors.get(target)
                    && let Ok((placement, connection)) = sessions.get(anchor)
                    && takes_broadcasts(placement, connection)
                {
                    add(connection);
                }
            }
        }
    }
}

fn encode_once(
    buffer: &mut PacketBuffer,
    payload: PacketPayload,
    telemetry: &mut BridgeTelemetry,
) -> mcrs_minecraft_protocol::Result<QueuedPacket> {
    let queued = QueuedPacket::from(payload);
    let QueuedPacket::Payload(payload) = queued else {
        return Ok(queued);
    };
    if let PacketPayload::PlayerChat(chat) = &payload {
        let body = encode_body(chat, &mut buffer.0)?;
        telemetry.encode_calls_total = telemetry.encode_calls_total.saturating_add(1);
        return Ok(QueuedPacket::PlayerChat(body));
    }
    let kind = payload_kind(&payload);
    let changes_prediction = payload_changes_prediction(&payload);
    buffer.0.clear();
    write_payload(buffer, payload)?;
    telemetry.encode_calls_total = telemetry.encode_calls_total.saturating_add(1);
    Ok(QueuedPacket::Encoded(EncodedPacket {
        kind,
        changes_prediction,
        life: PacketLife::Dispatch,
        packet: Bytes::copy_from_slice(&buffer.0),
    }))
}

#[derive(Default)]
struct PacketBuffer(Vec<u8>);

impl WritePacket for PacketBuffer {
    type Error = mcrs_minecraft_protocol::Error;

    fn write_packet_fallible<P>(&mut self, packet: &P) -> mcrs_minecraft_protocol::Result<()>
    where
        P: Encode + Packet,
    {
        packet.encode_with_id(&mut self.0)
    }
}

fn push_to_connection(
    mut queues: Query<'_, '_, &mut OutboundQueue>,
    telemetry: &mut BridgeTelemetry,
    pending: &mut PendingConnections,
    connection: Entity,
    packet: QueuedPacket,
) {
    let Ok(mut queue) = queues.get_mut(connection) else {
        telemetry.outbound_undelivered_total += 1;
        return;
    };
    if queue.total_len() == 0 {
        pending.connections.push(connection);
    }
    queue.push_queued(packet);
}

type Writers<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static mut OutboundQueue,
        &'static mut ServerSideConnection,
        Option<&'static mut Probes>,
        Option<&'static ConnectionState>,
        Option<&'static HostAnchorRef>,
    ),
>;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Flush {
    EndOfTick,
    BetweenTicks,
}

const MAX_UNSENT_BYTES: usize = 256 * 1024 * 1024;

#[cfg_attr(
    feature = "telemetry-tracy",
    tracing::instrument(name = "network::dispatch_encode", skip_all)
)]
#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::blocking_in_system,
        reason = "the move guard measures the time of a client tick in real time, which the game clock does not follow"
    )
)]
#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::alloc_in_tick,
        reason = "allocates for the disconnect text of a timed out connection, for a frame that the packet keeps for its connections, and for a batch above the size of a reused block"
    )
)]
#[cfg_attr(mcrs_lint, mcrs::alloc_sites(4))]
pub fn dispatch_encode(
    mut players: Writers,
    placements: Query<&SessionPlacement>,
    mut commands: Commands,
    mut telemetry: ResMut<BridgeTelemetry>,
    mut pending: ResMut<PendingConnections>,
    mut every: Local<Vec<Entity>>,
    mut frames: ResMut<BridgeFrames>,
    mut buffers: Local<ConnectionBuffers>,
    mut wakes: Local<Option<WriterWakes>>,
    runtime: Option<Res<NetworkRuntime>>,
) {
    every.extend(players.iter().map(|(entity, ..)| entity));
    pending.connections.clear();
    dispatch_listed(
        players.reborrow(),
        placements,
        &mut every,
        &mut pending.connections,
        commands.reborrow(),
        &mut telemetry,
        &mut frames,
        &mut buffers,
        wakes.get_or_insert_with(|| writer_wakes(runtime.as_deref())),
        Flush::EndOfTick,
    );
    every.clear();
}

pub fn release_frames(mut frames: ResMut<BridgeFrames>) {
    *frames = BridgeFrames::default();
}

pub fn dispatch_pending(
    mut players: Writers,
    placements: Query<&SessionPlacement>,
    mut commands: Commands,
    mut telemetry: ResMut<BridgeTelemetry>,
    mut pending: ResMut<PendingConnections>,
    mut frames: ResMut<BridgeFrames>,
    mut buffers: Local<ConnectionBuffers>,
    mut wakes: Local<Option<WriterWakes>>,
    runtime: Option<Res<NetworkRuntime>>,
) {
    let PendingConnections {
        connections,
        visiting,
    } = &mut *pending;
    mem::swap(connections, visiting);
    visiting.sort_unstable();
    visiting.dedup();
    dispatch_listed(
        players.reborrow(),
        placements,
        visiting,
        connections,
        commands.reborrow(),
        &mut telemetry,
        &mut frames,
        &mut buffers,
        wakes.get_or_insert_with(|| writer_wakes(runtime.as_deref())),
        Flush::BetweenTicks,
    );
    visiting.clear();
}

fn writer_wakes(runtime: Option<&NetworkRuntime>) -> WriterWakes {
    match runtime {
        Some(runtime) => WriterWakes::on_runtime(runtime.handle().clone()),
        None => WriterWakes::on_this_thread(),
    }
}

fn dispatch_listed(
    mut players: Writers<'_, '_>,
    placements: Query<'_, '_, &SessionPlacement>,
    listed: &mut Vec<Entity>,
    left_behind: &mut Vec<Entity>,
    mut commands: Commands<'_, '_>,
    telemetry: &mut BridgeTelemetry,
    frames: &mut BridgeFrames,
    buffers: &mut ConnectionBuffers,
    wakes: &mut WriterWakes,
    flush: Flush,
) {
    listed.retain(|&entity| {
        let Ok((entity, queue, mut conn, ..)) = players.get_mut(entity) else {
            return false;
        };
        let writable = ready_to_write(entity, &mut conn, commands.reborrow(), wakes);
        if writable {
            count_recipients(&queue, &conn.raw, frames);
        }
        writable
    });
    for &entity in listed.iter() {
        let Ok((entity, mut queue, mut conn, probes, state, anchor)) = players.get_mut(entity)
        else {
            continue;
        };
        let started = Instant::now();
        let layer_one = probes
            .filter(|_| {
                anchor
                    .and_then(|&HostAnchorRef(anchor)| placements.get(anchor).ok())
                    .is_some_and(|placement| in_play(placement, state))
            })
            .map(|probes| LayerOne {
                probes: probes.into_inner(),
                at: started,
                flush,
            });
        if let Some(layer_one) = &layer_one
            && layer_one.probes.overdue()
        {
            let reason = Text::translate("disconnect.timeout", []);
            conn.kick(commands.entity(entity), DisconnectCause::TimedOut, reason);
            continue;
        }
        write_queue(
            entity,
            &mut queue,
            &mut conn.raw,
            telemetry,
            frames,
            buffers,
            layer_one,
        );
        queue.count_write(started.elapsed());
        conn.raw.send_written_deferred(wakes);
        if conn.raw.unsent_bytes() > 0 {
            left_behind.push(entity);
        }
    }
    wakes.wake_all();
    frames.end_dispatch();
}

fn count_recipients(
    queue: &OutboundQueue,
    raw: &RawConnection<Transform>,
    frames: &mut BridgeFrames,
) {
    for queued in queue.iter() {
        match queued {
            QueuedPacket::Encoded(encoded) => {
                raw.add_shared_recipient(&encoded.packet, encoded.life, frames);
            }
            QueuedPacket::PlayerChat(body) => {
                raw.add_headed_recipient(
                    &queue.chat_index.head(),
                    body,
                    PacketLife::Dispatch,
                    frames,
                );
            }
            QueuedPacket::Payload(_) | QueuedPacket::Records(_) => {}
        }
    }
}

fn ready_to_write(
    entity: Entity,
    conn: &mut ServerSideConnection,
    mut commands: Commands<'_, '_>,
    wakes: &mut WriterWakes,
) -> bool {
    if let Some(end) = conn.raw.end() {
        conn.close(commands.entity(entity), end);
        return false;
    }

    conn.raw.flush_unsent_deferred(wakes);
    let unsent_bytes = conn.raw.unsent_bytes();
    if unsent_bytes > MAX_UNSENT_BYTES {
        warn!(
            conn = ?entity,
            unsent_bytes,
            "kick: the unsent bytes are over the limit"
        );
        conn.raw.discard_unsent();
        conn.end(commands.entity(entity), DisconnectCause::Overflow);
        return false;
    }
    true
}

struct LayerOne<'a> {
    probes: &'a mut Probes,
    at: Instant,
    flush: Flush,
}

const PACKETS_KEPT_WHILE_IDLE: usize = 32;

fn write_queue(
    entity: Entity,
    queue: &mut OutboundQueue,
    raw: &mut RawConnection<Transform>,
    telemetry: &mut BridgeTelemetry,
    frames: &mut BridgeFrames,
    buffers: &mut ConnectionBuffers,
    mut layer_one: Option<LayerOne<'_>>,
) {
    if let Some(LayerOne { probes, at, .. }) = layer_one.as_mut()
        && queue.total_len() > 0
    {
        write_ping(raw, buffers, probes.ping_before_writes(*at));
    }
    let OutboundQueue {
        packets,
        chat_index,
        ..
    } = queue;
    for queued in packets.drain(..) {
        trace!(
            conn = ?entity,
            kind = ?queued.kind(),
            "dispatch_encode"
        );
        if let Some(LayerOne { probes, .. }) = layer_one.as_mut() {
            probes.sent(&queued);
        }
        {
            match queued {
                QueuedPacket::PlayerChat(body) => {
                    telemetry.packets.count(PacketKind::Other);
                    let head = chat_index.head();
                    match raw.append_headed(head, &body, frames, buffers) {
                        Ok(append) => {
                            chat_index.advance();
                            count_append(append, body.len() as u64, telemetry);
                        }
                        Err(error) => {
                            warn!(conn = ?entity, "an outbound packet did not encode: {error:#}");
                        }
                    }
                }
                QueuedPacket::Payload(PacketPayload::PlayerChat(chat)) => {
                    telemetry.packets.count(PacketKind::Other);
                    let packet = ClientboundPlayerChat {
                        global_index: chat_index.next(),
                        body: chat.body(),
                    };
                    if append_packet(entity, raw, buffers, &packet, telemetry) {
                        chat_index.advance();
                    }
                }
                QueuedPacket::Payload(PacketPayload::OwnEntityState(packet)) => {
                    telemetry.packets.count(PacketKind::Other);
                    append_encoded(entity, raw, packet, telemetry, frames, buffers);
                }
                QueuedPacket::Payload(payload) => {
                    if matches!(
                        payload,
                        PacketPayload::Respawn(_) | PacketPayload::PlayerLogin(_)
                    ) {
                        raw.fence();
                    }
                    if matches!(payload, PacketPayload::PlayerLogin(_)) {
                        chat_index.start_play();
                    }
                    telemetry.packets.count(payload_kind(&payload));
                    if let Err(error) = write_payload(&mut raw.writer(buffers), payload) {
                        warn!(conn = ?entity, "an outbound packet did not encode: {error:#}");
                    } else {
                        telemetry.encode_calls_total =
                            telemetry.encode_calls_total.saturating_add(1);
                    }
                }
                QueuedPacket::Encoded(encoded) => {
                    telemetry.packets.count(encoded.kind);
                    append_encoded(entity, raw, encoded.packet, telemetry, frames, buffers);
                }
                QueuedPacket::Records(chunks) => {
                    for records in chunks {
                        telemetry.replication_bytes_total = telemetry
                            .replication_bytes_total
                            .saturating_add(records.len() as u64);
                        let Ok(packets) = raw.append_deferred(records, buffers) else {
                            break;
                        };
                        telemetry
                            .packets
                            .add(PacketKind::Replication, packets as u64);
                    }
                }
            }
        }
    }
    packets.shrink_to(PACKETS_KEPT_WHILE_IDLE);
    if let Some(LayerOne { probes, at, flush }) = layer_one
        && flush == Flush::EndOfTick
    {
        write_ping(raw, buffers, probes.end_tick(at));
    }
}

fn append_packet<P: Encode + Packet>(
    entity: Entity,
    raw: &mut RawConnection<Transform>,
    buffers: &mut ConnectionBuffers,
    packet: &P,
    telemetry: &mut BridgeTelemetry,
) -> bool {
    if let Err(error) = raw.append(packet, buffers) {
        warn!(conn = ?entity, "an outbound packet did not encode: {error:#}");
        false
    } else {
        telemetry.encode_calls_total = telemetry.encode_calls_total.saturating_add(1);
        true
    }
}

fn write_ping(
    raw: &mut RawConnection<Transform>,
    buffers: &mut ConnectionBuffers,
    ping: Option<i32>,
) {
    if let Some(id) = ping
        && let Err(error) = raw.append(&ClientboundPing { id }, buffers)
    {
        warn!("a ping did not encode: {error:#}");
    }
}

fn append_encoded(
    entity: Entity,
    raw: &mut RawConnection<Transform>,
    packet: Bytes,
    telemetry: &mut BridgeTelemetry,
    frames: &mut BridgeFrames,
    buffers: &mut ConnectionBuffers,
) {
    let bytes = packet.len() as u64;
    let append = match raw.append_shared(packet, frames, buffers) {
        Ok(append) => append,
        Err(error) => {
            warn!(conn = ?entity, "a shared packet could not be queued: {error}");
            return;
        }
    };
    count_append(append, bytes, telemetry);
}

fn count_append(append: SharedAppend, bytes: u64, telemetry: &mut BridgeTelemetry) {
    telemetry.shared_appends_total = telemetry.shared_appends_total.saturating_add(1);
    telemetry.shared_bytes_total = telemetry.shared_bytes_total.saturating_add(bytes);
    match append {
        SharedAppend::Unframed => {}
        SharedAppend::FrameFailed => {
            telemetry.shared_frame_failures_total =
                telemetry.shared_frame_failures_total.saturating_add(1);
        }
        SharedAppend::FrameMade => {
            telemetry.shared_frames_total = telemetry.shared_frames_total.saturating_add(1);
            telemetry.framed_appends_total = telemetry.framed_appends_total.saturating_add(1);
        }
        SharedAppend::FrameReused => {
            telemetry.framed_appends_total = telemetry.framed_appends_total.saturating_add(1);
        }
    }
}

fn write_payload<W: WritePacket>(sink: &mut W, data: PacketPayload) -> Result<(), W::Error>
where
    W::Error: From<mcrs_minecraft_protocol::Error>,
{
    match data {
        PacketPayload::LightUpdate(p) => sink.write_packet_fallible(&p),
        PacketPayload::BlockUpdate(p) => sink.write_packet_fallible(&p),
        PacketPayload::SectionBlocksUpdate(p) => sink.write_packet_fallible(&p),
        PacketPayload::BlockEntityData(p) => sink.write_packet_fallible(&p),
        PacketPayload::BlockEvent(p) => sink.write_packet_fallible(&p),
        PacketPayload::LevelEvent(p) => sink.write_packet_fallible(&p),
        PacketPayload::BlockChangedAck(p) => sink.write_packet_fallible(&p),
        PacketPayload::BlockDestruction(p) => sink.write_packet_fallible(&p),
        PacketPayload::Disconnect { .. } => Err(mcrs_minecraft_protocol::Error::invalid(
            "a disconnect reached the encoder instead of its connection",
        )
        .into()),
        PacketPayload::ChunkUnload(p) => sink.write_packet_fallible(&p),
        PacketPayload::EntityPosSync(p) => sink.write_packet_fallible(&p),
        PacketPayload::GameEvent(p) => sink.write_packet_fallible(&p),
        PacketPayload::PlayerLookAt(p) => sink.write_packet_fallible(&p),
        PacketPayload::PlayerAbilities(p) => sink.write_packet_fallible(&p),
        PacketPayload::ChunkLoad { .. }
        | PacketPayload::Commands { .. }
        | PacketPayload::Replication(_)
        | PacketPayload::OwnEntityState(_) => Err(mcrs_minecraft_protocol::Error::invalid(
            "a serialized packet reached the encoder",
        )
        .into()),
        PacketPayload::ChunkBatchStart(p) => sink.write_packet_fallible(&p),
        PacketPayload::ChunkBatchFinished(p) => sink.write_packet_fallible(&p),
        PacketPayload::PlayerLogin(p) => sink.write_packet_fallible(&p),
        PacketPayload::Respawn(p) => sink.write_packet_fallible(&p),
        PacketPayload::OpLevelEntityEvent(p) => sink.write_packet_fallible(&p),
        PacketPayload::SetChunkCacheCenter(p) => sink.write_packet_fallible(&p),
        PacketPayload::SetChunkCacheRadius(p) => sink.write_packet_fallible(&p),
        PacketPayload::PlayerInfoUpdate { entry } => {
            sink.write_packet_fallible(&ClientboundPlayerInfoUpdate {
                actions: PlayerListActions::new()
                    .with_add_player(true)
                    .with_update_game_mode(true)
                    .with_update_listed(true),
                entries: Cow::Borrowed(std::slice::from_ref(&PlayerListEntry {
                    player_uuid: entry.player_uuid,
                    username: entry.username.as_str(),
                    properties: Cow::Borrowed(entry.properties.as_slice()),
                    game_mode: entry.game_mode,
                    listed: entry.listed,
                    ..Default::default()
                })),
            })
        }
        PacketPayload::TabList(p) => sink.write_packet_fallible(&p),
        PacketPayload::PlayerPosition(p) => sink.write_packet_fallible(&p),
        PacketPayload::SystemChat(p) => sink.write_packet_fallible(&p),
        PacketPayload::PlayerChat(_) => Err(mcrs_minecraft_protocol::Error::invalid(
            "a player chat reached the encoder without its index",
        )
        .into()),
        PacketPayload::DisguisedChat(p) => sink.write_packet_fallible(&p),
        PacketPayload::CommandSuggestions(p) => sink.write_packet_fallible(&p),
        PacketPayload::SetTime(p) => sink.write_packet_fallible(&p),
        PacketPayload::ChangeDifficulty(p) => sink.write_packet_fallible(&p),
        PacketPayload::TickingState(p) => sink.write_packet_fallible(&p),
        PacketPayload::TickingStep(p) => sink.write_packet_fallible(&p),
        PacketPayload::SetHealth(p) => sink.write_packet_fallible(&p),
        PacketPayload::HurtAnimation(p) => sink.write_packet_fallible(&p),
        PacketPayload::PlayerCombatKill(p) => sink.write_packet_fallible(&p),
        PacketPayload::SetHeldSlot(p) => sink.write_packet_fallible(&p),
        PacketPayload::ContainerSetContent(p) => sink.write_packet_fallible(&p),
        PacketPayload::ContainerSetSlot(p) => sink.write_packet_fallible(&p),
        PacketPayload::SetCursorItem(p) => sink.write_packet_fallible(&p),
        PacketPayload::OpenScreen(p) => sink.write_packet_fallible(&p),
        PacketPayload::ContainerClose(p) => sink.write_packet_fallible(&p),
        PacketPayload::CustomPayload { channel, data } => {
            if data.len() > MAX_CLIENTBOUND_PAYLOAD {
                return Err(mcrs_minecraft_protocol::Error::from(ErrorKind::TooLong {
                    len: data.len(),
                    max: MAX_CLIENTBOUND_PAYLOAD,
                })
                .into());
            }
            let raw = RawBytes(data.as_ref());
            sink.write_packet_fallible(&ClientboundCustomPayload(ClientboundPayload::Raw(
                ClientboundRawPayload {
                    channel: channel.as_location(),
                    data: Bounded(Cow::Borrowed(&raw)),
                },
            )))
        }
    }
}

#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::alloc_in_tick,
        reason = "allocates only when a client is disconnected or a packet is rejected: the translated disconnect text, the malformed packet cause and the connection calls into the network crate that build the refusal"
    )
)]
#[cfg_attr(mcrs_lint, mcrs::alloc_sites(20))]
pub fn bridge_inbound(
    mut conns: Populated<(
        Entity,
        &mut ServerSideConnection,
        &mut InboundPacketRate,
        Option<&HostAnchorRef>,
        &ConnectionState,
        Option<&mut Probes>,
    )>,
    rate_limit: Option<Res<InboundRateLimit>>,
    mut commands: Commands,
    sessions: Query<(&Session, &SessionPlacement)>,
    mut dim_inputs: ResMut<DimInputs>,
    mut dispatcher: ResMut<PacketDispatcher>,
    mut reports: Local<Vec<Report>>,
) {
    let rate_limit = rate_limit.as_deref().copied().unwrap_or_default();
    for (entity, mut conn, mut rate, anchor_ref, state, mut probes) in conns.iter_mut() {
        if *state != ConnectionState::Game {
            continue;
        }
        let placed = anchor_ref
            .and_then(|&HostAnchorRef(anchor)| sessions.get(anchor).ok())
            .map(|(&Session(session), placement)| (session, placement.place()));
        if let Some((_, Place::Preparing(_) | Place::Joining(_))) = placed {
            if let Some(end) = conn.raw.reader_end() {
                conn.close(commands.entity(entity), end);
            }
            continue;
        }

        for _ in 0..PACKETS_PER_PASS {
            let Some(pkt) = conn.receive(commands.entity(entity), &mut rate, rate_limit) else {
                break;
            };

            let trigger = match dispatcher.dispatch(ConnectionState::Game, pkt.id, &pkt.payload) {
                Ok(trigger) => trigger,
                Err(malformed) => {
                    conn.reject(commands.entity(entity), &malformed);
                    break;
                }
            };
            let action = check_play(
                pkt.verdict,
                probes.as_deref_mut(),
                pkt.timestamp,
                &mut reports,
            );
            for report in reports.drain(..) {
                trace!(conn = ?entity, ?report, "a movement check reports");
            }
            if action == Action::Drop {
                continue;
            }
            if let Action::Disconnect(refused) = action {
                match refused.translation_key() {
                    Some(key) => {
                        conn.kick(
                            commands.entity(entity),
                            DisconnectCause::IllegalMove,
                            Text::translate(key, []),
                        );
                    }
                    None => conn.reject(
                        commands.entity(entity),
                        &Malformed {
                            cause: refused.to_string(),
                            log: None,
                        },
                    ),
                }
                break;
            }
            if let Some(trigger) = trigger {
                trigger.raise(commands.reborrow(), entity, pkt.payload.clone());
                if let Some((session, Place::InDim(dim))) = placed {
                    dim_inputs.send_serverbound(
                        dim,
                        InboundPlayerPacket {
                            session,
                            id: pkt.id,
                            data: pkt.payload,
                            trigger,
                            acknowledged_tick: probes
                                .as_deref()
                                .map_or(0, Probes::acknowledged_tick),
                            arrival: pkt.timestamp,
                        },
                    );
                }
            }
            if dispatcher.ends_state(ConnectionState::Game, pkt.id) {
                break;
            }
        }
    }
}

fn check_play(
    verdict: Option<Verdict>,
    probes: Option<&mut Probes>,
    arrival: Instant,
    reports: &mut Vec<Report>,
) -> Action {
    match (verdict, probes) {
        (Some(Verdict::Disconnect(refused)), _) => Action::Disconnect(refused),
        (Some(Verdict::Pass(checked)), Some(probes)) => probes.check(&checked, arrival, reports),
        _ => Action::Forward,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_ecs::entity::Entity;
    use bevy_ecs::message::MessageRegistry;
    use bevy_ecs::system::{IntoSystem, System};
    use bevy_ecs::world::World;

    use crate::session::SessionBundle;
    use mcrs_minecraft_engine_bus::to_target;
    use mcrs_minecraft_engine_session::PlayerSession;
    use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundSetTime;

    #[test]
    fn a_broadcast_reaches_only_connections_in_play() {
        let mut world = World::new();
        world.init_resource::<SessionAnchors>();
        MessageRegistry::register_message::<OutboundPlayerPacket>(&mut world);
        world.init_resource::<BridgeTelemetry>();
        world.init_resource::<PendingConnections>();
        let dim = world.spawn_empty().id();
        let states = [
            ConnectionState::Login,
            ConnectionState::Configuration,
            ConnectionState::Game,
        ];
        let connections: Vec<Entity> = states
            .iter()
            .zip(1..)
            .map(|(&state, session)| {
                let anchor = world
                    .spawn(SessionBundle::placed(
                        PlayerSession(session),
                        SessionPlacement::new(Place::InDim(dim), 0),
                    ))
                    .id();
                world
                    .spawn((OutboundQueue::default(), state, HostAnchorRef(anchor)))
                    .id()
            })
            .collect();

        let targets = [
            PacketTarget::AllPlayers,
            PacketTarget::AllInDim(dim),
            PacketTarget::PlayerSet((1..=3).map(PlayerSession).collect()),
        ];
        for target in targets {
            world
                .resource_mut::<Messages<OutboundPlayerPacket>>()
                .write(to_target(
                    target,
                    PacketPayload::SetTime(ClientboundSetTime {
                        game_time: 0,
                        clocks: Vec::new(),
                    }),
                ));
        }
        let mut system = IntoSystem::into_system(bridge_outbound);
        system.initialize(&mut world);
        let _ = system.run((), &mut world);
        system.apply_deferred(&mut world);

        let delivered: Vec<(ConnectionState, usize)> = states
            .iter()
            .zip(&connections)
            .map(|(&state, &connection)| {
                let queued = world.get::<OutboundQueue>(connection).unwrap().total_len();
                (state, queued)
            })
            .collect();
        assert_eq!(
            delivered,
            vec![
                (ConnectionState::Login, 0),
                (ConnectionState::Configuration, 0),
                (ConnectionState::Game, 3),
            ]
        );
    }
}
