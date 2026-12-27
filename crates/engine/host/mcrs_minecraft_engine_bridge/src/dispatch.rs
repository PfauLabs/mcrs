use std::mem;

use bevy_ecs::change_detection::{DetectChanges, Ref};
use bevy_ecs::entity::{Entity, EntityHashSet, EntityIndexSet};
use bevy_ecs::query::With;
use bevy_ecs::system::{Commands, Local, ParamSet, Query, Res, ResMut};
use bevy_ecs::world::World;
use bevy_tasks::{ComputeTaskPool, TaskPool};
use bytes::{Bytes, BytesMut};
use mcrs_minecraft_engine_bus::{CrowdPicks, DisconnectCause, PacketPayload};
use mcrs_minecraft_engine_connection::{
    BridgeTelemetry, ConnectionBuffers, NetworkRuntime, PacketKind, ServerSideConnection,
};
use mcrs_minecraft_network::{
    EndReason, FrameJobs, FrameLane, Instant, RawConnection, Recipients, SendError, SharedAppend,
    SharedBlocks, TransformLoan, WriterWakes,
};
use mcrs_minecraft_protocol::frame::{FrameTransform, PacketLife};
use mcrs_minecraft_protocol::{
    ConnectionState, Decode, EndpointProfile, PackedPacket, PacketUnpacker, RECORD_LENGTH_BYTES,
    record_packets,
};
use mcrs_minecraft_protocol_translation::Transform;
use mcrs_minecraft_text::RawText;
use tracing::{trace, warn};

use crate::bridge::{BridgeFrames, PendingConnections, bridge_outbound, release_scenery};
use crate::bridge_queue::OutboundQueue;
use crate::crowd_batches::{CrowdBatches, Lenders, RowDemand, RowDemands, RowForms, write_picks};
use crate::payload_text::write_payload;
use crate::queued_packet::{EncodedPacket, PacketRun, QueuedPacket, payload_kind};

type Writers<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static mut OutboundQueue,
        &'static mut ServerSideConnection,
    ),
>;

type Connections<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static OutboundQueue,
        Option<Ref<'static, ConnectionState>>,
    ),
    With<ServerSideConnection>,
>;

const TICKS_PER_SWEEP: u32 = 20;

pub(crate) const ROUND: usize = 1024;

const LARGE_ROUND: usize = 8 * ROUND;

const VISIT_WORK: usize = 2;

const PICKS_PER_WORK: usize = 16;

const TRANSLATED_PACKET_WORK: usize = 4;

const TRANSLATED_BYTES_PER_WORK: usize = 64;

const MIN_LANE_WORK: usize = 256;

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
    mut players: ParamSet<(Connections, Writers)>,
    mut commands: Commands,
    mut telemetry: ResMut<BridgeTelemetry>,
    mut pending: ResMut<PendingConnections>,
    mut sweep: Local<u32>,
    mut frames: ResMut<BridgeFrames>,
    mut buffers: Local<DispatchBuffers>,
    mut wakes: Local<Option<WriterWakes>>,
    runtime: Option<Res<NetworkRuntime>>,
) {
    let turn = *sweep;
    *sweep = turn.wrapping_add(1) % TICKS_PER_SWEEP;
    let connections = players.p0();
    let due = connections.iter().filter(|(entity, queue, state)| {
        !queue.is_empty()
            || is_joining(state.as_ref())
            || entity.index_u32() % TICKS_PER_SWEEP == turn
    });
    pending.visiting.extend(due.map(|(entity, ..)| entity));
    dispatch_visiting(
        players.p1(),
        &mut pending,
        commands.reborrow(),
        &mut telemetry,
        &mut frames,
        &mut buffers,
        wakes.get_or_insert_with(|| writer_wakes(runtime.as_deref())),
    );
}

fn is_joining(state: Option<&Ref<'_, ConnectionState>>) -> bool {
    state.is_none_or(|state| **state != ConnectionState::Game || state.is_changed())
}

pub fn run_pending_flush(world: &mut World) {
    if !world.contains_resource::<PendingConnections>() {
        return;
    }
    if let Err(error) = world.run_system_cached(bridge_outbound) {
        warn!("the outbound packets were not bridged: {error}");
    }
    if let Err(error) = world.run_system_cached(release_scenery) {
        warn!("the held scenery was not released: {error}");
    }
    if let Err(error) = world.run_system_cached(dispatch_pending) {
        warn!("the pending connections were not written: {error}");
    }
}

pub fn release_frames(mut frames: ResMut<BridgeFrames>, mut pending: ResMut<PendingConnections>) {
    *frames = BridgeFrames::default();
    pending.batches.release();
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
    dispatch_visiting(
        players.reborrow(),
        &mut pending,
        commands.reborrow(),
        &mut telemetry,
        &mut frames,
        &mut buffers,
        wakes.get_or_insert_with(|| writer_wakes(runtime.as_deref())),
    );
}

fn dispatch_visiting(
    players: Writers<'_, '_>,
    pending: &mut PendingConnections,
    commands: Commands<'_, '_>,
    telemetry: &mut BridgeTelemetry,
    frames: &mut BridgeFrames,
    buffers: &mut DispatchBuffers,
    wakes: &mut WriterWakes,
) {
    let PendingConnections {
        connections,
        visiting,
        leaving,
        batches,
        ..
    } = pending;
    visiting.extend(connections.drain(..));
    visiting.sort_unstable();
    leave_in_order(visiting, leaving);
    dispatch_listed(
        players,
        visiting,
        connections,
        commands,
        telemetry,
        frames,
        batches,
        buffers,
        wakes,
    );
    batches.release();
    visiting.clear();
}

fn leave_in_order(listed: &mut EntityIndexSet, leaving: &mut EntityIndexSet) {
    if leaving.is_empty() {
        return;
    }
    listed.sort_unstable_by_key(|&connection| {
        let turn = leaving.get_index_of(&connection);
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

#[derive(Default)]
pub struct DispatchBuffers {
    lanes: Vec<DispatchLane>,
    forms: FormLanes,
    rows: RowForms,
    gone: EntityHashSet,
    works: Vec<usize>,
}

struct DispatchLane {
    buffers: ConnectionBuffers,
    unpacker: PacketUnpacker,
    recipients: Recipients<Transform>,
    blocks: SharedBlocks<Transform>,
    demands: RowDemands,
    written: BytesMut,
    telemetry: BridgeTelemetry,
    wakes: WriterWakes,
}

impl Default for DispatchLane {
    fn default() -> Self {
        Self {
            buffers: ConnectionBuffers::default(),
            unpacker: PacketUnpacker::default(),
            recipients: Recipients::default(),
            blocks: SharedBlocks::default(),
            demands: RowDemands::default(),
            written: BytesMut::new(),
            telemetry: BridgeTelemetry::default(),
            wakes: WriterWakes::on_this_thread(),
        }
    }
}

#[derive(Clone, Copy)]
struct Shared<'a> {
    frames: &'a BridgeFrames,
    batches: &'a CrowdBatches,
    rows: &'a RowForms,
}

struct Visit<'w> {
    entity: Entity,
    queue: &'w mut OutboundQueue,
    conn: &'w mut ServerSideConnection,
    turn: Turn,
    work: usize,
}

#[derive(Clone, Copy)]
enum Turn {
    Ready,
    Ended(EndReason),
    Overflow,
    PeerLeft(Option<DisconnectCause>),
    Kicked,
    Unfinished,
    Sent,
}

fn dispatch_listed(
    mut players: Writers<'_, '_>,
    listed: &mut EntityIndexSet,
    left_behind: &mut Vec<Entity>,
    mut commands: Commands<'_, '_>,
    telemetry: &mut BridgeTelemetry,
    frames: &mut BridgeFrames,
    batches: &CrowdBatches,
    buffers: &mut DispatchBuffers,
    wakes: &mut WriterWakes,
) {
    let DispatchBuffers {
        lanes,
        forms,
        rows,
        gone,
        works,
    } = buffers;
    let pool = ComputeTaskPool::try_get().map(|pool| &**pool);
    let lane_count = lane_count(pool);
    lanes.resize_with(lane_count, DispatchLane::default);

    visit_rounds(
        players.reborrow(),
        listed,
        |round| share(pool, round, lanes, |visit| visit.work, prepare),
        |visit| {
            if settle_prepared(visit, commands.reborrow()) {
                works.push(visit.work);
            } else {
                gone.insert(visit.entity);
            }
        },
    );
    if !gone.is_empty() {
        listed.retain(|connection| !gone.contains(connection));
        gone.clear();
    }
    for lane in lanes.iter_mut() {
        frames.count(&mut lane.recipients);
        rows.count(&mut lane.demands);
    }
    make_rows(players.reborrow(), rows, batches, pool, lane_count);
    let made = forms.make(players.reborrow(), frames, pool, lane_count);
    telemetry.shared_frames_total = telemetry.shared_frames_total.saturating_add(made);

    let shared = Shared {
        frames,
        batches,
        rows,
    };
    let mut works = works.drain(..);
    visit_rounds(
        players,
        listed,
        |round| {
            for (visit, work) in round.iter_mut().flatten().zip(works.by_ref()) {
                visit.work = work;
            }
            let work_of = |visit: &Visit<'_>| visit.work;
            share(pool, round, lanes, work_of, |visit, lane| {
                write(visit, lane, shared);
            });
        },
        |visit| {
            if settle_written(visit, commands.reborrow(), wakes) {
                left_behind.push(visit.entity);
            }
        },
    );
    for lane in lanes {
        lane.blocks.clear();
        lane.unpacker = PacketUnpacker::default();
        wakes.absorb(&mut lane.wakes);
        add_telemetry(telemetry, mem::take(&mut lane.telemetry));
    }
    wakes.wake_all();
    frames.end_dispatch();
}

fn visit_rounds(
    mut players: Writers<'_, '_>,
    listed: &EntityIndexSet,
    mut turn: impl FnMut(&mut [Option<Visit<'_>>]),
    mut settle: impl FnMut(&mut Visit<'_>),
) {
    let connections = players.iter_many_unique_mut(listed).flatten();
    let visits = connections.map(|(entity, queue, conn)| Visit {
        entity,
        queue: queue.into_inner(),
        conn: conn.into_inner(),
        turn: Turn::Ready,
        work: VISIT_WORK,
    });
    let turn = |round: &mut [Option<Visit<'_>>]| {
        turn(round);
        round.iter_mut().flatten().for_each(&mut settle);
    };
    if listed.len() > ROUND {
        in_rounds::<LARGE_ROUND, _>(visits, turn);
    } else {
        in_rounds::<ROUND, _>(visits, turn);
    }
}

pub(crate) fn in_rounds<const SLOTS: usize, Visited>(
    mut visits: impl Iterator<Item = Visited>,
    mut turn: impl FnMut(&mut [Option<Visited>]),
) {
    let mut slots = [const { None }; SLOTS];
    loop {
        let mut filled = 0usize;
        for (slot, visit) in slots.iter_mut().zip(visits.by_ref()) {
            *slot = Some(visit);
            filled = filled.saturating_add(1);
        }
        let round = slots.get_mut(..filled).unwrap_or_default();
        if round.is_empty() {
            return;
        }
        turn(round);
    }
}

pub(crate) fn lane_count(pool: Option<&TaskPool>) -> usize {
    pool.map_or(1, |pool| pool.thread_num().max(2))
}

pub(crate) fn share<Visited: Send, Lane: Send>(
    pool: Option<&TaskPool>,
    round: &mut [Option<Visited>],
    lanes: &mut [Lane],
    work_of: impl Fn(&Visited) -> usize,
    turn: impl Fn(&mut Visited, &mut Lane) + Sync,
) {
    let turn = &turn;
    let parts = equal_parts(round, lanes.len(), work_of);
    run_all(
        pool,
        parts.zip(lanes).map(|(visits, lane)| {
            move || {
                for visit in visits.iter_mut().flatten() {
                    turn(visit, lane);
                }
            }
        }),
    );
}

fn equal_parts<Visited>(
    mut rest: &mut [Option<Visited>],
    lanes: usize,
    work_of: impl Fn(&Visited) -> usize,
) -> impl Iterator<Item = &mut [Option<Visited>]> {
    let work_of = move |visit: &Option<Visited>| visit.as_ref().map_or(0, &work_of);
    let mut left = rest.iter().map(&work_of).fold(0, usize::saturating_add);
    let used = (left / MIN_LANE_WORK).clamp(1, lanes.max(1));
    (1..=used).rev().map_while(move |lanes| {
        let equal = left / lanes;
        let mut taken = 0usize;
        let mut len = 0usize;
        for work in rest.iter().map(&work_of) {
            let is_nearer = taken.saturating_add(work / 2) <= equal;
            if lanes > 1 && len > 0 && !is_nearer {
                break;
            }
            taken = taken.saturating_add(work);
            len = len.saturating_add(1);
        }
        left = left.saturating_sub(taken);
        rest.split_off_mut(..len).filter(|part| !part.is_empty())
    })
}

fn run_all<Work: FnOnce() + Send>(pool: Option<&TaskPool>, lanes: impl Iterator<Item = Work>) {
    let mut lanes = lanes.fuse().peekable();
    let Some(own) = lanes.next() else {
        return;
    };
    match pool {
        Some(pool) if lanes.peek().is_some() => {
            pool.scope_with_executor(false, None, |scope| {
                for lane in lanes {
                    scope.spawn(async move { lane() });
                }
                own();
            });
        }
        _ => {
            own();
            lanes.for_each(|lane| lane());
        }
    }
}

#[derive(Default)]
struct FormLanes {
    jobs: FrameJobs<Transform>,
    lanes: Vec<FrameLane<Transform>>,
}

impl FormLanes {
    fn make(
        &mut self,
        players: Writers<'_, '_>,
        frames: &mut BridgeFrames,
        pool: Option<&TaskPool>,
        lane_count: usize,
    ) -> u64 {
        let Self { jobs, lanes } = self;
        lanes.resize_with(lane_count, FrameLane::default);
        jobs.plan(frames, lanes);
        for (lender, transform) in lanes.iter_mut().flat_map(FrameLane::transforms) {
            let lender = Entity::try_from_bits(lender);
            if let Some(Ok((.., conn))) = lender.map(|lender| players.get(lender)) {
                *transform = Some(conn.raw.clone_transform());
            }
        }
        let busy = lanes.iter_mut().filter(|lane| lane.has_jobs());
        run_all(pool, busy.map(|lane| move || lane.run()));
        lanes.iter_mut().map(|lane| lane.finish(frames)).sum()
    }
}

fn make_rows(
    mut players: Writers<'_, '_>,
    rows: &mut RowForms,
    batches: &CrowdBatches,
    pool: Option<&TaskPool>,
    lane_count: usize,
) {
    let used = rows.plan(batches, lane_count);
    let pool = pool.filter(|_| used > 1);
    each_loan(
        players.reborrow(),
        rows.loans(),
        RawConnection::lend_transform,
    );
    run_all(pool, rows.parts().map(|part| move || part.run(batches)));
    each_loan(players, rows.loans(), RawConnection::end_loan);
    run_all(pool, rows.wanted().map(|form| move || form.join()));
}

fn each_loan<'a>(
    mut players: Writers<'_, '_>,
    loans: impl Iterator<Item = &'a mut TransformLoan<Transform>>,
    turn: impl Fn(&mut RawConnection<Transform>, &mut TransformLoan<Transform>),
) {
    for loan in loans {
        let lender = Entity::try_from_bits(loan.lender());
        if let Some(Ok((.., mut conn))) = lender.map(|lender| players.get_mut(lender)) {
            turn(&mut conn.raw, loan);
        }
    }
}

fn prepare(visit: &mut Visit<'_>, lane: &mut DispatchLane) {
    let Visit {
        entity,
        queue,
        conn,
        turn,
        work,
    } = visit;
    if let Some(end) = conn.raw.end() {
        *turn = Turn::Ended(end);
        return;
    }
    conn.raw.flush_unsent_deferred(&mut lane.wakes);
    let unsent_bytes = conn.raw.unsent_bytes();
    if unsent_bytes > MAX_UNSENT_BYTES {
        warn!(
            conn = ?entity,
            unsent_bytes,
            "kick: the unsent bytes are over the limit"
        );
        conn.raw.discard_unsent();
        *turn = Turn::Overflow;
        return;
    }
    if conn.raw.peer_left() {
        *turn = Turn::PeerLeft(drop_queue(queue, &mut lane.telemetry));
        return;
    }
    lane.recipients.visit(entity.to_bits());
    *work = count_recipients(
        queue,
        &conn.raw,
        *entity,
        &mut lane.recipients,
        &mut lane.demands,
    )
    .saturating_add(1);
}

fn count_recipients(
    queue: &OutboundQueue,
    raw: &RawConnection<Transform>,
    lender: Entity,
    recipients: &mut Recipients<Transform>,
    demands: &mut RowDemands,
) -> usize {
    let translates = raw.profile() != EndpointProfile::NATIVE;
    let mut work = 0usize;
    for queued in queue.iter() {
        let added = match queued {
            QueuedPacket::Encoded(EncodedPacket { life, packet, .. }) => {
                let is_shared = raw.add_shared_recipient(packet, *life, recipients);
                (!is_shared).then(|| translation_work(1, packet.len()))
            }
            QueuedPacket::Column(packet) => {
                let is_shared = raw.add_packed_recipient(packet, recipients);
                (!is_shared).then(|| translation_work(1, packet.unpacked_len()))
            }
            QueuedPacket::PlayerChat(body) => {
                raw.add_headed_recipient(
                    &queue.chat_index.head(),
                    body,
                    PacketLife::Dispatch,
                    recipients,
                );
                None
            }
            QueuedPacket::Run(run) => {
                let is_shared =
                    raw.add_run_recipient(&run.records, run.subjects, run.life, recipients);
                (!is_shared).then(|| translation_work(run.count as usize, run.records.len()))
            }
            QueuedPacket::Disconnect { .. } => break,
            QueuedPacket::Records(blocks) => {
                let blocks_work = blocks.iter().map(|block| {
                    if translates {
                        translation_work(record_packets(block).count(), block.len())
                    } else {
                        1
                    }
                });
                Some(blocks_work.fold(0, usize::saturating_add))
            }
            QueuedPacket::Crowd(CrowdPicks { batch, picks }) => {
                let picks = picks.len();
                let form = raw.records_form();
                if let Some(form) = form {
                    demands.add(RowDemand {
                        batch: *batch,
                        form,
                        picks,
                        lenders: Lenders::one(lender),
                    });
                }
                if translates && form.is_none() {
                    Some(translation_work(picks, 0))
                } else {
                    Some(picks / PICKS_PER_WORK)
                }
            }
            QueuedPacket::Payload(_) => translates.then_some(TRANSLATED_PACKET_WORK),
        };
        work = work
            .saturating_add(1)
            .saturating_add(added.unwrap_or_default());
    }
    work
}

fn translation_work(packets: usize, bytes: usize) -> usize {
    packets
        .saturating_mul(TRANSLATED_PACKET_WORK)
        .saturating_add(bytes / TRANSLATED_BYTES_PER_WORK)
}

fn settle_prepared(visit: &Visit<'_>, mut commands: Commands<'_, '_>) -> bool {
    let connection = commands.entity(visit.entity);
    match visit.turn {
        Turn::Ended(end) => visit.conn.close(connection, end),
        Turn::Overflow => visit.conn.end(connection, DisconnectCause::Overflow),
        Turn::PeerLeft(Some(cause)) => visit.conn.end(connection, cause),
        Turn::PeerLeft(None) => {}
        Turn::Ready | Turn::Kicked | Turn::Unfinished | Turn::Sent => return true,
    }
    false
}

fn write(visit: &mut Visit<'_>, lane: &mut DispatchLane, shared: Shared<'_>) {
    let Visit {
        entity,
        queue,
        conn,
        turn,
        ..
    } = visit;
    if !queue.is_empty() {
        let started = Instant::now();
        let is_written = write_queue(*entity, queue, &mut conn.raw, lane, shared);
        queue.count_write(started.elapsed());
        if !is_written {
            *turn = Turn::Kicked;
            return;
        }
    }
    *turn = send(conn, &mut lane.wakes);
}

fn send(conn: &mut ServerSideConnection, wakes: &mut WriterWakes) -> Turn {
    conn.raw.send_written_deferred(wakes);
    if conn.raw.unsent_bytes() > 0 || conn.raw.end().is_some() {
        Turn::Unfinished
    } else {
        Turn::Sent
    }
}

fn settle_written(
    visit: &mut Visit<'_>,
    mut commands: Commands<'_, '_>,
    wakes: &mut WriterWakes,
) -> bool {
    if matches!(visit.turn, Turn::Kicked) {
        let kick = visit.queue.packets.pop_front();
        visit.queue.packets.clear();
        if let Some(QueuedPacket::Disconnect { cause, reason }) = kick {
            let connection = commands.entity(visit.entity);
            let reason = reason
                .as_ref()
                .and_then(|reason| RawText::decode(&mut &reason[..]).ok());
            visit.conn.kick_written(connection, cause, reason.as_ref());
        }
        visit.turn = send(visit.conn, wakes);
    }
    matches!(visit.turn, Turn::Unfinished)
}

fn add_telemetry(total: &mut BridgeTelemetry, lane: BridgeTelemetry) {
    let BridgeTelemetry {
        disconnects,
        outbound_messages_consumed_total,
        outbound_undelivered_total,
        encode_calls_total,
        shared_appends_total,
        shared_bytes_total,
        shared_frames_total,
        shared_frame_failures_total,
        framed_appends_total,
        replication_bytes_total,
        packets,
    } = lane;
    for (cause, count) in disconnects.iter() {
        total.disconnects.add(cause, count);
    }
    for (kind, count) in packets.iter() {
        total.packets.add(kind, count);
    }
    for (total, count) in [
        (
            &mut total.outbound_messages_consumed_total,
            outbound_messages_consumed_total,
        ),
        (
            &mut total.outbound_undelivered_total,
            outbound_undelivered_total,
        ),
        (&mut total.encode_calls_total, encode_calls_total),
        (&mut total.shared_appends_total, shared_appends_total),
        (&mut total.shared_bytes_total, shared_bytes_total),
        (&mut total.shared_frames_total, shared_frames_total),
        (
            &mut total.shared_frame_failures_total,
            shared_frame_failures_total,
        ),
        (&mut total.framed_appends_total, framed_appends_total),
        (&mut total.replication_bytes_total, replication_bytes_total),
    ] {
        *total = total.saturating_add(count);
    }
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

const PACKETS_KEPT_WHILE_IDLE: usize = 4;

fn write_queue(
    entity: Entity,
    queue: &mut OutboundQueue,
    raw: &mut RawConnection<Transform>,
    lane: &mut DispatchLane,
    shared: Shared<'_>,
) -> bool {
    let Shared { frames, .. } = shared;
    let DispatchLane {
        buffers,
        unpacker,
        blocks,
        written,
        telemetry,
        ..
    } = lane;
    let OutboundQueue {
        packets,
        chat_index,
        ..
    } = queue;
    while let Some(queued) =
        packets.pop_front_if(|queued| !matches!(queued, QueuedPacket::Disconnect { .. }))
    {
        trace!(
            conn = ?entity,
            kind = ?queued.kind(),
            "dispatch_encode"
        );
        match queued {
            QueuedPacket::Disconnect { .. } => {}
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
            QueuedPacket::Column(packet) => {
                telemetry.packets.count(PacketKind::Chunk);
                append_column(entity, raw, &packet, telemetry, frames, buffers, unpacker);
            }
            QueuedPacket::Run(run) => {
                append_run(entity, raw, run, telemetry, frames, buffers);
            }
            QueuedPacket::Crowd(picks) => {
                append_picks(raw, &picks, shared, written, buffers, telemetry);
            }
            QueuedPacket::Records(chunks) => {
                for records in chunks {
                    telemetry.replication_bytes_total = telemetry
                        .replication_bytes_total
                        .saturating_add(records.len() as u64);
                    let Ok(packets) = raw.append_deferred(records, blocks, buffers) else {
                        break;
                    };
                    telemetry
                        .packets
                        .add(PacketKind::Replication, packets as u64);
                }
            }
        }
    }
    let is_empty = packets.is_empty();
    if is_empty {
        packets.shrink_to(PACKETS_KEPT_WHILE_IDLE);
    }
    is_empty
}

fn append_picks(
    raw: &mut RawConnection<Transform>,
    picks: &CrowdPicks,
    shared: Shared<'_>,
    written: &mut BytesMut,
    buffers: &mut ConnectionBuffers,
    telemetry: &mut BridgeTelemetry,
) {
    let Some(batch) = shared.batches.get(picks.batch) else {
        telemetry.outbound_undelivered_total =
            telemetry.outbound_undelivered_total.saturating_add(1);
        return;
    };
    let source = &batch.table;
    let rows = batch.picks(&picks.picks);
    let bytes = rows
        .iter()
        .filter_map(|&row| source.range(row))
        .fold(0u64, |bytes, row| bytes.saturating_add(row.len() as u64));
    telemetry.replication_bytes_total = telemetry.replication_bytes_total.saturating_add(bytes);
    let appended = raw.append_deferred_with(written, |transform, out| {
        let form = transform.records_form();
        let made = form.and_then(|form| shared.rows.find(&form, picks.batch));
        write_picks(source, rows, made, transform, buffers, out)
    });
    if let Ok(packets) = appended {
        telemetry
            .packets
            .add(PacketKind::Replication, packets as u64);
    }
}

fn append_encoded(
    entity: Entity,
    raw: &mut RawConnection<Transform>,
    packet: Bytes,
    telemetry: &mut BridgeTelemetry,
    frames: &BridgeFrames,
    buffers: &mut ConnectionBuffers,
) {
    let bytes = packet.len() as u64;
    let append = raw.append_shared(packet, frames, buffers);
    count_shared(entity, append, bytes, telemetry);
}

fn append_column(
    entity: Entity,
    raw: &mut RawConnection<Transform>,
    packet: &PackedPacket,
    telemetry: &mut BridgeTelemetry,
    frames: &BridgeFrames,
    buffers: &mut ConnectionBuffers,
    unpacker: &mut PacketUnpacker,
) {
    let bytes = packet.unpacked_len() as u64;
    let append = raw.append_packed(packet, frames, buffers, unpacker);
    count_shared(entity, append, bytes, telemetry);
}

fn count_shared(
    entity: Entity,
    append: Result<SharedAppend, SendError>,
    bytes: u64,
    telemetry: &mut BridgeTelemetry,
) {
    match append {
        Ok(append) => count_append(append, 1, bytes, telemetry),
        Err(error) => {
            warn!(conn = ?entity, "a shared packet could not be queued: {error}");
        }
    }
}

fn append_run(
    entity: Entity,
    raw: &mut RawConnection<Transform>,
    run: PacketRun,
    telemetry: &mut BridgeTelemetry,
    frames: &BridgeFrames,
    buffers: &mut ConnectionBuffers,
) {
    let packets = u64::from(run.count);
    telemetry.packets.add(run.kind, packets);
    let headers = packets.saturating_mul(RECORD_LENGTH_BYTES as u64);
    let bytes = (run.records.len() as u64).saturating_sub(headers);
    match raw.append_run(run.records, run.subjects, frames, buffers) {
        Ok(append) => count_append(append, packets, bytes, telemetry),
        Err(error) => {
            warn!(conn = ?entity, "a shared run could not be queued: {error}");
        }
    }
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
        SharedAppend::Framed => {
            telemetry.framed_appends_total = telemetry.framed_appends_total.saturating_add(packets);
        }
    }
}
