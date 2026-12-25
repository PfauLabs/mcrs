use bevy_ecs::schedule::ScheduleLabel;

use bevy_ecs::entity::Entity;
use bevy_ecs::message::Messages;
use bevy_ecs::prelude::Commands;
use bevy_ecs::query::With;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::{EntityCommands, Local, Populated, Query, Res, ResMut};
use bevy_ecs::world::World;

#[derive(ScheduleLabel, Debug, Clone, PartialEq, Eq, Hash)]
pub struct OutboundFlush;

pub type BridgeFrames = SharedFrames<Transform>;

#[derive(Resource, Default)]
pub struct PendingConnections {
    connections: Vec<Entity>,
    visiting: Vec<Entity>,
    leaving: Vec<Entity>,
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

use bevy_tasks::{ComputeTaskPool, TaskPool};
use bytes::{Bytes, BytesMut};
use mcrs_minecraft_engine_bus::DisconnectCause;
use mcrs_minecraft_engine_connection::{BridgeTelemetry, PacketKind};
use mcrs_minecraft_engine_connection::{ConnectionBuffers, NetworkRuntime, ServerSideConnection};
use mcrs_minecraft_engine_connection::{InboundPacketRate, InboundRateLimit};
use mcrs_minecraft_engine_packet_events::{Malformed, PacketDispatcher};
use mcrs_minecraft_network::{
    FrameJobs, FrameLane, Instant, RawConnection, SharedAppend, SharedFrames, WriterWakes,
};
use mcrs_minecraft_protocol::ConnectionState;
use mcrs_minecraft_protocol::common::{
    ClientboundPayload, ClientboundRawPayload, MAX_CLIENTBOUND_PAYLOAD,
};
use mcrs_minecraft_protocol::frame::PacketLife;
use mcrs_minecraft_protocol::{
    Bounded, Encode, ErrorKind, Packet, RECORD_LENGTH_BYTES, RawBytes, WritePacket, write_record,
};
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundCustomPayload, ClientboundPlayerChat,
};
use mcrs_minecraft_protocol_translation::Transform;
use mcrs_minecraft_text::Text;
use std::borrow::Cow;
use std::iter::Peekable;
use std::mem;
use std::slice;
use tracing::{debug, trace, warn};

use crate::bridge_queue::{EncodedPacket, OutboundQueue, PacketRun, QueuedPacket, payload_kind};
use crate::dim_inputs::DimInputs;
use crate::player_chat_index::encode_body;
use crate::session::{HostAnchorRef, SessionConnection};
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, PacketPayload, PacketTarget};
use mcrs_minecraft_engine_session::{
    Place, PlayerSession, Session, SessionAnchors, SessionPlacement,
};
use mcrs_minecraft_engine_shared::InboundPlayerPacket;
use mcrs_minecraft_move_validate::Verdict;

const PACKETS_PER_PASS: usize = 256;

const MAX_RUN_BYTES: usize = 64 * 1024;

#[derive(Default)]
pub struct OutboundScratch {
    recipients: Vec<Entity>,
    buffer: PacketBuffer,
    run: RunBuffer,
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
    mut telemetry: ResMut<BridgeTelemetry>,
    mut pending: ResMut<PendingConnections>,
    mut scratch: Local<OutboundScratch>,
) {
    let OutboundScratch {
        recipients,
        buffer,
        run,
    } = &mut *scratch;
    let mut messages = messages.drain().peekable();
    while let Some(msg) = messages.next() {
        telemetry.outbound_messages_consumed_total += 1;
        recipients.clear();
        resolve_recipients(
            &msg,
            &anchors,
            sessions.reborrow(),
            &states,
            recipients,
            &mut telemetry,
        );
        let Some((&last, rest)) = recipients.split_last() else {
            continue;
        };
        let continues = !rest.is_empty()
            && messages
                .peek()
                .is_some_and(|next| continues_run(&msg, next));
        let packet = match msg.data {
            payload if rest.is_empty() => Ok(QueuedPacket::from(payload)),
            _ if continues => match run.encode(msg, &mut messages, &mut telemetry) {
                Some(run) => Ok(QueuedPacket::Run(run)),
                None => continue,
            },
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

fn resolve_recipients(
    msg: &OutboundPlayerPacket,
    anchors: &SessionAnchors,
    mut sessions: PlacedSessions,
    states: &Query<&ConnectionState>,
    recipients: &mut Vec<Entity>,
    telemetry: &mut BridgeTelemetry,
) {
    let disconnects = matches!(msg.data, PacketPayload::Disconnect { .. });
    let reached = |placement: &SessionPlacement, connection: Option<&SessionConnection>| {
        let connection = connection?.entity();
        let in_play = placement.place().attached().is_some()
            && states.get(connection).ok() == Some(&ConnectionState::Game);
        (disconnects || in_play).then_some(connection)
    };
    let named = match &msg.target {
        PacketTarget::SinglePlayer(session) => slice::from_ref(session),
        PacketTarget::PlayerSet(set) => set.as_slice(),
        PacketTarget::AllInDim(dim) => {
            recipients.extend(
                sessions
                    .iter()
                    .filter(|(placement, _)| {
                        let place = placement.place();
                        place.in_world() && place.dim() == Some(*dim)
                    })
                    .filter_map(|(placement, connection)| reached(placement, connection)),
            );
            return;
        }
        PacketTarget::AllPlayers => {
            recipients.extend(
                sessions
                    .iter()
                    .filter_map(|(placement, connection)| reached(placement, connection)),
            );
            return;
        }
    };
    for &session in named {
        if session == PlayerSession::SERVER {
            continue;
        }
        let mut place = None;
        if let Some(anchor) = anchors.get(session)
            && let Ok((mut placement, connection)) = sessions.get_mut(anchor)
        {
            if let (PacketPayload::PlayerLogin(_), Place::Joining(dim)) =
                (&msg.data, placement.place())
            {
                placement.set(Place::InDim(dim));
            }
            if let Some(connection) = reached(&placement, connection) {
                recipients.push(connection);
                continue;
            }
            place = Some(placement.place());
        }
        telemetry.outbound_undelivered_total += 1;
        debug!(?session, ?place, "a packet for a player was dropped");
    }
}

fn continues_run(first: &OutboundPlayerPacket, next: &OutboundPlayerPacket) -> bool {
    matches!(
        first.target,
        PacketTarget::AllPlayers | PacketTarget::AllInDim(_)
    ) && mem::discriminant(&first.data) == mem::discriminant(&next.data)
        && first.target == next.target
        && !matches!(
            first.data,
            PacketPayload::Disconnect { .. }
                | PacketPayload::ChunkLoad { .. }
                | PacketPayload::Commands { .. }
                | PacketPayload::PlayerInfo(_)
                | PacketPayload::Replication(_)
                | PacketPayload::OwnEntityState(_)
                | PacketPayload::PlayerChat(_)
        )
}

#[derive(Default)]
struct RunBuffer(BytesMut);

impl RunBuffer {
    fn encode(
        &mut self,
        first: OutboundPlayerPacket,
        messages: &mut Peekable<impl Iterator<Item = OutboundPlayerPacket>>,
        telemetry: &mut BridgeTelemetry,
    ) -> Option<PacketRun> {
        let kind = payload_kind(&first.data);
        let mut count = 0u32;
        let mut next = Some(first);
        while let Some(message) = next {
            next = if self.0.len() < MAX_RUN_BYTES {
                messages.next_if(|next| continues_run(&message, next))
            } else {
                None
            };
            telemetry.outbound_messages_consumed_total = telemetry
                .outbound_messages_consumed_total
                .saturating_add(u64::from(next.is_some()));
            match write_payload(self, message.data) {
                Ok(()) => {
                    count = count.saturating_add(1);
                    telemetry.encode_calls_total = telemetry.encode_calls_total.saturating_add(1);
                }
                Err(error) => warn!("an outbound packet did not encode: {error:#}"),
            }
        }
        let records = Bytes::copy_from_slice(&self.0);
        self.0.clear();
        (count > 0).then_some(PacketRun {
            kind,
            count,
            records,
        })
    }
}

impl WritePacket for RunBuffer {
    type Error = mcrs_minecraft_protocol::Error;

    fn write_packet_fallible<P>(&mut self, packet: &P) -> mcrs_minecraft_protocol::Result<()>
    where
        P: Encode + Packet,
    {
        write_record(&mut self.0, packet)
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
    buffer.0.clear();
    write_payload(buffer, payload)?;
    telemetry.encode_calls_total = telemetry.encode_calls_total.saturating_add(1);
    Ok(QueuedPacket::Encoded(EncodedPacket {
        kind,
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
        telemetry.outbound_undelivered_total = telemetry
            .outbound_undelivered_total
            .saturating_add(packet.count() as u64);
        return;
    };
    if queue.is_empty() {
        pending.connections.push(connection);
    }
    if matches!(packet, QueuedPacket::Disconnect { .. }) {
        pending.leaving.push(connection);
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
    ),
>;

const MAX_LENDERS: usize = 256;

const MAX_UNSENT_BYTES: usize = 256 * 1024 * 1024;

#[cfg_attr(
    feature = "telemetry-tracy",
    tracing::instrument(name = "network::dispatch_encode", skip_all)
)]
#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::blocking_in_system,
        reason = "the write time of a connection is real time, which the game clock does not follow"
    )
)]
pub fn dispatch_encode(
    mut players: Writers,
    mut commands: Commands,
    mut telemetry: ResMut<BridgeTelemetry>,
    mut pending: ResMut<PendingConnections>,
    mut every: Local<Vec<Entity>>,
    mut frames: ResMut<BridgeFrames>,
    mut buffers: Local<DispatchBuffers>,
    mut wakes: Local<Option<WriterWakes>>,
    runtime: Option<Res<NetworkRuntime>>,
) {
    every.extend(players.iter().map(|(entity, ..)| entity));
    pending.connections.clear();
    leave_in_order(&mut every, &mut pending.leaving);
    dispatch_listed(
        players.reborrow(),
        &mut every,
        &mut pending.connections,
        commands.reborrow(),
        &mut telemetry,
        &mut frames,
        &mut buffers,
        wakes.get_or_insert_with(|| writer_wakes(runtime.as_deref())),
    );
    every.clear();
}

pub fn release_frames(mut frames: ResMut<BridgeFrames>) {
    *frames = BridgeFrames::default();
}

pub fn dispatch_pending(
    mut players: Writers,
    mut commands: Commands,
    mut telemetry: ResMut<BridgeTelemetry>,
    mut pending: ResMut<PendingConnections>,
    mut frames: ResMut<BridgeFrames>,
    mut buffers: Local<DispatchBuffers>,
    mut wakes: Local<Option<WriterWakes>>,
    runtime: Option<Res<NetworkRuntime>>,
) {
    let PendingConnections {
        connections,
        visiting,
        leaving,
    } = &mut *pending;
    mem::swap(connections, visiting);
    visiting.sort_unstable();
    visiting.dedup();
    leave_in_order(visiting, leaving);
    dispatch_listed(
        players.reborrow(),
        visiting,
        connections,
        commands.reborrow(),
        &mut telemetry,
        &mut frames,
        &mut buffers,
        wakes.get_or_insert_with(|| writer_wakes(runtime.as_deref())),
    );
    visiting.clear();
}

fn leave_in_order(listed: &mut [Entity], leaving: &mut Vec<Entity>) {
    if leaving.is_empty() {
        return;
    }
    listed.sort_unstable_by_key(|&connection| {
        let turn = leaving.iter().position(|&left| left == connection);
        (turn.unwrap_or(leaving.len()), connection)
    });
    leaving.clear();
}

fn writer_wakes(runtime: Option<&NetworkRuntime>) -> WriterWakes {
    match runtime {
        Some(runtime) => WriterWakes::on_runtime(runtime.handle().clone()),
        None => WriterWakes::on_this_thread(),
    }
}

fn dispatch_listed(
    mut players: Writers<'_, '_>,
    listed: &mut Vec<Entity>,
    left_behind: &mut Vec<Entity>,
    mut commands: Commands<'_, '_>,
    telemetry: &mut BridgeTelemetry,
    frames: &mut BridgeFrames,
    buffers: &mut DispatchBuffers,
    wakes: &mut WriterWakes,
) {
    let DispatchBuffers {
        connection: buffers,
        jobs,
    } = buffers;
    listed.retain(|&entity| {
        let Ok((entity, mut queue, mut conn)) = players.get_mut(entity) else {
            return false;
        };
        if !ready_to_write(entity, &mut conn, commands.reborrow(), wakes) {
            return false;
        }
        if conn.raw.peer_left() {
            if let Some(cause) = drop_queue(&mut queue, telemetry) {
                conn.end(commands.entity(entity), cause);
            }
            return false;
        }
        count_recipients(&queue, &conn.raw, frames);
        true
    });
    if let Some(pool) = ComputeTaskPool::try_get() {
        jobs.make_shared_forms(players.reborrow(), listed, frames, pool);
    }
    for &entity in listed.iter() {
        let Ok((entity, mut queue, mut conn)) = players.get_mut(entity) else {
            continue;
        };
        if !queue.is_empty() {
            let started = Instant::now();
            write_queue(
                commands.entity(entity),
                &mut queue,
                &mut conn,
                telemetry,
                frames,
                buffers,
            );
            queue.count_write(started.elapsed());
        }
        conn.raw.send_written_deferred(wakes);
        if conn.raw.unsent_bytes() > 0 {
            left_behind.push(entity);
        }
    }
    wakes.wake_all();
    frames.end_dispatch();
}

#[derive(Default)]
pub struct DispatchBuffers {
    connection: ConnectionBuffers,
    jobs: DispatchJobs,
}

#[derive(Default)]
struct DispatchJobs {
    plan: FrameJobs<Transform>,
    lanes: Vec<FrameLane<Transform>>,
}

impl DispatchJobs {
    fn make_shared_forms(
        &mut self,
        mut players: Writers<'_, '_>,
        listed: &[Entity],
        frames: &mut BridgeFrames,
        pool: &TaskPool,
    ) {
        let Self { plan, lanes } = self;
        let lane_count = pool.thread_num().max(2);
        if !plan.plan(frames, lane_count) {
            return;
        }
        lanes.resize_with(lane_count, FrameLane::default);
        for (lender, &entity) in listed.iter().take(MAX_LENDERS).enumerate() {
            if !plan.awaits_lender() {
                break;
            }
            if let Ok((.., mut conn)) = players.get_mut(entity) {
                conn.raw.lend_transform(lender, plan, lanes);
            }
        }
        run_lanes(pool, lanes);
        plan.finish(lanes, frames, |loan| {
            let lender = listed.get(loan.lender);
            if let Some(Ok((.., mut conn))) = lender.map(|&entity| players.get_mut(entity)) {
                conn.raw.end_loan(loan);
            }
        });
    }
}

fn run_lanes(pool: &TaskPool, lanes: &mut [FrameLane<Transform>]) {
    let mut lanes = lanes.iter_mut().filter(|lane| lane.has_jobs());
    let Some(own) = lanes.next() else {
        return;
    };
    pool.scope_with_executor(false, None, |scope| {
        for lane in lanes {
            scope.spawn(async move { lane.run() });
        }
        own.run();
    });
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
            QueuedPacket::Run(run) => raw.add_run_recipient(&run.records, frames),
            QueuedPacket::Disconnect { .. } => return,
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

fn drop_queue(
    queue: &mut OutboundQueue,
    telemetry: &mut BridgeTelemetry,
) -> Option<DisconnectCause> {
    for packet in queue.packets.drain(..) {
        if let QueuedPacket::Disconnect { cause, .. } = packet {
            return Some(cause);
        }
        telemetry.outbound_undelivered_total = telemetry
            .outbound_undelivered_total
            .saturating_add(packet.count() as u64);
    }
    None
}

const PACKETS_KEPT_WHILE_IDLE: usize = 32;

fn write_queue(
    connection: EntityCommands,
    queue: &mut OutboundQueue,
    conn: &mut ServerSideConnection,
    telemetry: &mut BridgeTelemetry,
    frames: &mut BridgeFrames,
    buffers: &mut ConnectionBuffers,
) {
    let entity = connection.id();
    let raw = &mut conn.raw;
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
        match queued {
            QueuedPacket::Disconnect { cause, reason } => {
                conn.kick(connection, cause, reason);
                return;
            }
            QueuedPacket::PlayerChat(body) => {
                telemetry.packets.count(PacketKind::Other);
                let head = chat_index.head();
                match raw.append_headed(head, &body, frames, buffers) {
                    Ok(append) => {
                        chat_index.advance();
                        count_append(append, 1, body.len() as u64, telemetry);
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
                    telemetry.encode_calls_total = telemetry.encode_calls_total.saturating_add(1);
                }
            }
            QueuedPacket::Encoded(encoded) => {
                telemetry.packets.count(encoded.kind);
                append_encoded(entity, raw, encoded.packet, telemetry, frames, buffers);
            }
            QueuedPacket::Run(run) => {
                let packets = u64::from(run.count);
                telemetry.packets.add(run.kind, packets);
                let headers = packets.saturating_mul(RECORD_LENGTH_BYTES as u64);
                let bytes = (run.records.len() as u64).saturating_sub(headers);
                match raw.append_run(run.records, frames, buffers) {
                    Ok(append) => count_append(append, packets, bytes, telemetry),
                    Err(error) => {
                        warn!(conn = ?entity, "a shared run could not be queued: {error}");
                    }
                }
            }
            QueuedPacket::Records(chunks) => {
                for records in chunks {
                    telemetry.replication_bytes_total = telemetry
                        .replication_bytes_total
                        .saturating_add(records.len() as u64);
                    let Ok(packets) = raw.append_deferred(records, frames, buffers) else {
                        break;
                    };
                    telemetry
                        .packets
                        .add(PacketKind::Replication, packets as u64);
                }
            }
        }
    }
    packets.shrink_to(PACKETS_KEPT_WHILE_IDLE);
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
    count_append(append, 1, bytes, telemetry);
}

fn count_append(append: SharedAppend, packets: u64, bytes: u64, telemetry: &mut BridgeTelemetry) {
    telemetry.shared_appends_total = telemetry.shared_appends_total.saturating_add(packets);
    telemetry.shared_bytes_total = telemetry.shared_bytes_total.saturating_add(bytes);
    match append {
        SharedAppend::Unframed => {}
        SharedAppend::FrameFailed => {
            telemetry.shared_frame_failures_total = telemetry
                .shared_frame_failures_total
                .saturating_add(packets);
        }
        SharedAppend::FrameMade => {
            telemetry.shared_frames_total = telemetry.shared_frames_total.saturating_add(packets);
            telemetry.framed_appends_total = telemetry.framed_appends_total.saturating_add(packets);
        }
        SharedAppend::FrameReused => {
            telemetry.framed_appends_total = telemetry.framed_appends_total.saturating_add(packets);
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
        | PacketPayload::PlayerInfo(_)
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
    )>,
    rate_limit: Option<Res<InboundRateLimit>>,
    mut commands: Commands,
    sessions: Query<(&Session, &SessionPlacement)>,
    mut dim_inputs: ResMut<DimInputs>,
    mut dispatcher: ResMut<PacketDispatcher>,
) {
    let rate_limit = rate_limit.as_deref().copied().unwrap_or_default();
    for (entity, mut conn, mut rate, anchor_ref, state) in conns.iter_mut() {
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
            if pkt.verdict == Some(Verdict::Drop) {
                continue;
            }
            if let Some(Verdict::Disconnect(refused)) = pkt.verdict {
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

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_ecs::entity::Entity;
    use bevy_ecs::message::MessageRegistry;
    use bevy_ecs::system::{IntoSystem, System};
    use bevy_ecs::world::World;

    use crate::session::SessionBundle;
    use mcrs_minecraft_engine_bus::to_target;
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
                        SessionPlacement::new(Place::InDim(dim)),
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
