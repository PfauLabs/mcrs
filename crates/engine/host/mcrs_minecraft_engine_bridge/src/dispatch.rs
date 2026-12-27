use std::mem;
use std::task::Poll;

use bevy_ecs::change_detection::{DetectChanges, Ref};
use bevy_ecs::entity::{Entity, EntityHashSet, EntityIndexSet};
use bevy_ecs::message::Messages;
use bevy_ecs::query::With;
use bevy_ecs::system::{Commands, Local, ParamSet, Query, Res, ResMut, SystemParam};
use bevy_ecs::world::World;
use bevy_tasks::{AsyncComputeTaskPool, ComputeTaskPool, TaskPool};
use bytes::BytesMut;
use mcrs_minecraft_engine_bus::{CrowdPicks, DisconnectCause, PacketPayload};
use mcrs_minecraft_engine_connection::{
    BridgeTelemetry, ConnectionBuffers, NetworkRuntime, PacketKind, ServerSideConnection, TickWake,
    WakingTask,
};
use mcrs_minecraft_network::{
    EndReason, FrameJobs, FrameTask, FrameUse, Instant, PlannedForms, PoolWork, RawConnection,
    Recipients, SendError, SharedAppend, SharedBlocks, TransformLoan, WriterWakes,
};
use mcrs_minecraft_numeric::kept_capacity;
use mcrs_minecraft_protocol::frame::{FrameTransform, PacketHead, PacketLife};
use mcrs_minecraft_protocol::{
    ConnectionState, Decode, EndpointProfile, PacketUnpacker, RECORD_LENGTH_BYTES, record_packets,
};
use mcrs_minecraft_protocol_translation::Transform;
use mcrs_minecraft_text::RawText;
use tracing::{trace, warn};

use crate::bridge::{
    BridgeFrames, OpenFrames, PendingConnections, bridge_outbound, release_scenery,
};
use crate::bridge_queue::{OutboundQueue, PacketCost, QueueEntry};
use crate::crowd_batches::{CrowdBatches, Lenders, RowDemand, RowDemands, RowForms, write_picks};
use crate::payload_text::write_payload;
use crate::queued_packet::{EncodedPacket, QueuedPacket, payload_kind};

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
    commands: Commands,
    mut sweep: Local<u32>,
    mut dispatch: Dispatch,
) {
    let turn = *sweep;
    *sweep = turn.wrapping_add(1) % TICKS_PER_SWEEP;
    let connections = players.p0();
    let due = connections.iter().filter(|(entity, queue, state)| {
        queue.has_unplanned()
            || is_joining(state.as_ref())
            || entity.index_u32() % TICKS_PER_SWEEP == turn
    });
    let due = due.map(|(entity, ..)| entity);
    dispatch.pending.visiting.extend(due);
    dispatch.run(players.p1(), commands);
    dispatch.end_tick();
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
    pending.rows = RowForms::default();
    pending.open_frames.clear();
    pending.waiting.clear();
    pending.scratch = DispatchScratch::default();
}

pub fn dispatch_pending(players: Writers, commands: Commands, mut dispatch: Dispatch) {
    dispatch.run(players, commands);
}

#[derive(SystemParam)]
pub struct Dispatch<'w> {
    telemetry: ResMut<'w, BridgeTelemetry>,
    pending: ResMut<'w, PendingConnections>,
    frames: ResMut<'w, BridgeFrames>,
    works: Option<ResMut<'w, Messages<PoolWork>>>,
    waker: Option<Res<'w, TickWake>>,
    runtime: Option<Res<'w, NetworkRuntime>>,
}

impl Dispatch<'_> {
    fn run(&mut self, mut players: Writers<'_, '_>, mut commands: Commands<'_, '_>) {
        self.take_made_frames();
        let pool = ComputeTaskPool::try_get().map(|pool| &**pool);
        let pending = &mut *self.pending;
        pending.visiting.extend(pending.connections.drain(..));
        pending.visiting.sort_unstable();
        leave_in_order(&mut pending.visiting, &pending.leaving);
        let lanes = &mut pending.scratch.lanes;
        lanes.resize_with(lane_count(pool), DispatchLane::default);
        while !self.pending.visiting.is_empty() {
            self.prepare_listed(players.reborrow(), commands.reborrow(), pool);
            self.make_rows(players.reborrow(), pool);
            self.make_frames(players.reborrow());
            self.write_listed(players.reborrow(), commands.reborrow(), pool);
        }
        self.end_lanes();
        let pending = &mut *self.pending;
        release_batches(&players, pending);
        let PendingConnections {
            leaving, waiting, ..
        } = pending;
        leaving.retain(|connection| waiting.contains_key(connection));
        self.frames.end_dispatch(|connection| {
            Entity::try_from_bits(connection).is_some_and(|entity| waiting.contains_key(&entity))
        });
    }

    fn take_made_frames(&mut self) {
        let PendingConnections {
            open_frames,
            waiting,
            visiting,
            ended_sources,
            ..
        } = &mut *self.pending;
        open_frames.retain_mut(|OpenFrames { forms, task }| {
            let made = match task.poll() {
                Poll::Pending => return true,
                Poll::Ready(made) => made,
            };
            ended_sources.extend(forms.sources());
            if let (Some(made), Some(works)) = (&made, &mut self.works) {
                works.write(made.work);
            }
            forms.end(made, &mut self.frames);
            false
        });
        if !ended_sources.is_empty() {
            ended_sources.sort_unstable();
            waiting.retain(|&connection, source| {
                let is_ended = ended_sources.binary_search(source).is_ok();
                if is_ended {
                    visiting.insert(connection);
                }
                !is_ended
            });
            ended_sources.clear();
        }
    }

    fn prepare_listed(
        &mut self,
        players: Writers<'_, '_>,
        mut commands: Commands<'_, '_>,
        pool: Option<&TaskPool>,
    ) {
        let PendingConnections {
            visiting: listed,
            waiting,
            batches,
            scratch: DispatchScratch { lanes, gone, .. },
            ..
        } = &mut *self.pending;
        let batches = &*batches;
        visit_rounds(players, listed, |round| {
            share(
                pool,
                round,
                lanes,
                |_| VISIT_WORK,
                |visit, lane| prepare(visit, lane, batches),
            );
            for visit in round.iter().flatten() {
                if !settle_prepared(visit, commands.reborrow()) {
                    gone.insert(visit.entity);
                    waiting.swap_remove(&visit.entity);
                }
            }
        });
        if !gone.is_empty() {
            listed.retain(|connection| !gone.contains(connection));
            gone.clear();
        }
    }

    fn make_rows(&mut self, mut players: Writers<'_, '_>, pool: Option<&TaskPool>) {
        let PendingConnections {
            rows,
            batches,
            scratch: DispatchScratch { lanes, .. },
            ..
        } = &mut *self.pending;
        let batches = &*batches;
        for lane in &mut *lanes {
            rows.count(&mut lane.demands);
        }
        let used = rows.plan(batches, lanes.len());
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

    fn make_frames(&mut self, mut players: Writers<'_, '_>) {
        let PendingConnections {
            open_frames,
            scratch: DispatchScratch { lanes, jobs, .. },
            ..
        } = &mut *self.pending;
        let frames = &mut *self.frames;
        for lane in lanes {
            frames.count(&mut lane.recipients);
        }
        let threads = AsyncComputeTaskPool::try_get().map_or(1, |pool| pool.thread_num());
        let tasks = jobs.start(frames, threads, |lender, request| {
            let lender = Entity::try_from_bits(lender);
            if let Some(Ok((.., mut conn))) = lender.map(|lender| players.get_mut(lender)) {
                conn.raw.serve(request);
            }
        });
        for (forms, task) in tasks {
            spawn(forms, task, self.waker.as_deref(), open_frames, frames);
        }
    }

    fn write_listed(
        &mut self,
        players: Writers<'_, '_>,
        mut commands: Commands<'_, '_>,
        pool: Option<&TaskPool>,
    ) {
        let PendingConnections {
            connections: left_behind,
            visiting: listed,
            waiting,
            rows,
            batches,
            scratch:
                DispatchScratch {
                    lanes,
                    at_barrier,
                    wakes,
                    ..
                },
            ..
        } = &mut *self.pending;
        let wakes = wakes.get_or_insert_with(|| writer_wakes(self.runtime.as_deref()));
        let waits = &mut self.telemetry.frame_waits_total;
        let shared = Shared {
            frames: &self.frames,
            batches,
            rows,
        };
        visit_rounds(players, listed, |round| {
            let work_of = |visit: &Visit<'_>| {
                if waiting.contains_key(&visit.entity) {
                    1
                } else {
                    visit.queue.work().saturating_add(1)
                }
            };
            share(pool, round, lanes, work_of, |visit, lane| {
                write(visit, lane, shared);
            });
            for visit in round.iter_mut().flatten() {
                if matches!(visit.turn, Turn::Barrier) {
                    at_barrier.insert(visit.entity);
                    continue;
                }
                if settle_written(visit, commands.reborrow(), wakes) {
                    left_behind.push(visit.entity);
                }
                let Some(source) = visit.queue.waits_for() else {
                    waiting.swap_remove(&visit.entity);
                    continue;
                };
                if waiting.insert(visit.entity, source) != Some(source) {
                    *waits = waits.saturating_add(1);
                }
            }
        });
        listed.clear();
        mem::swap(at_barrier, listed);
    }

    fn end_lanes(&mut self) {
        let DispatchScratch { lanes, wakes, .. } = &mut self.pending.scratch;
        let wakes = wakes.get_or_insert_with(|| writer_wakes(self.runtime.as_deref()));
        let telemetry = &mut *self.telemetry;
        for lane in lanes {
            lane.blocks.clear();
            lane.unpacker = PacketUnpacker::default();
            wakes.absorb(&mut lane.wakes);
            add_telemetry(telemetry, mem::take(&mut lane.telemetry));
        }
        wakes.wake_all();
        telemetry.shared_frames_total = telemetry
            .shared_frames_total
            .saturating_add(self.frames.take_made());
    }

    fn end_tick(&mut self) {
        self.frames.end_tick();
        for lane in &mut self.pending.scratch.lanes {
            lane.release_spare();
        }
    }
}

fn release_batches(players: &Writers<'_, '_>, pending: &mut PendingConnections) {
    let PendingConnections {
        batches, waiting, ..
    } = pending;
    if batches.is_empty() {
        return;
    }
    for (_, queue, _) in players.iter_many(waiting.keys()).flatten() {
        for packet in queue.iter() {
            if let QueuedPacket::Crowd(picks) = packet {
                batches.name(picks.batch);
            }
        }
    }
    batches.release_unnamed();
}

fn leave_in_order(listed: &mut EntityIndexSet, leaving: &EntityIndexSet) {
    if leaving.is_empty() {
        return;
    }
    listed.sort_unstable_by_key(|&connection| {
        let turn = leaving.get_index_of(&connection);
        (turn.unwrap_or(leaving.len()), connection)
    });
}

fn writer_wakes(runtime: Option<&NetworkRuntime>) -> WriterWakes {
    match runtime {
        Some(runtime) => WriterWakes::on_runtime(runtime.handle().clone()),
        None => WriterWakes::on_this_thread(),
    }
}

#[derive(Default)]
pub(crate) struct DispatchScratch {
    lanes: Vec<DispatchLane>,
    jobs: FrameJobs<Transform>,
    gone: EntityHashSet,
    at_barrier: EntityIndexSet,
    wakes: Option<WriterWakes>,
}

struct DispatchLane {
    buffers: ConnectionBuffers,
    unpacker: PacketUnpacker,
    recipients: Recipients<Transform>,
    blocks: SharedBlocks<Transform>,
    demands: RowDemands,
    written: BytesMut,
    most_written: usize,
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
            most_written: 0,
            telemetry: BridgeTelemetry::default(),
            wakes: WriterWakes::on_this_thread(),
        }
    }
}

impl DispatchLane {
    fn release_spare(&mut self) {
        let kept = |used, capacity| kept_capacity(used, capacity).max(capacity / 2);
        self.recipients.release_spare(kept);
        let capacity = self.written.capacity();
        let kept = kept(mem::take(&mut self.most_written), capacity);
        if kept < capacity {
            self.written = BytesMut::with_capacity(kept);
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
}

#[derive(Clone, Copy)]
enum Turn {
    Ready,
    Ended(EndReason),
    Overflow,
    PeerLeft(Option<DisconnectCause>),
    Kicked,
    Barrier,
    Unfinished,
    Sent,
}

fn visit_rounds(
    mut players: Writers<'_, '_>,
    listed: &EntityIndexSet,
    turn: impl FnMut(&mut [Option<Visit<'_>>]),
) {
    let connections = players.iter_many_unique_mut(listed).flatten();
    let visits = connections.map(|(entity, queue, conn)| Visit {
        entity,
        queue: queue.into_inner(),
        conn: conn.into_inner(),
        turn: Turn::Ready,
    });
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

fn spawn(
    forms: PlannedForms<Transform>,
    task: FrameTask<Transform>,
    waker: Option<&TickWake>,
    open_frames: &mut Vec<OpenFrames>,
    frames: &mut BridgeFrames,
) {
    let run = move || task.run();
    let spawned = match waker {
        Some(waker) => WakingTask::spawn(waker.muxer_waker(), run),
        None => Err(run),
    };
    match spawned {
        Ok(task) => open_frames.push(OpenFrames { forms, task }),
        Err(run) => forms.end(Some(run()), frames),
    }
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

fn prepare(visit: &mut Visit<'_>, lane: &mut DispatchLane, batches: &CrowdBatches) {
    let Visit {
        entity,
        queue,
        conn,
        turn,
    } = visit;
    if let Some(end) = conn.raw.end() {
        *turn = Turn::Ended(end);
        return;
    }
    conn.raw.flush_unsent_deferred(&mut lane.wakes);
    let held_bytes = queue.held_bytes(|packet| batches.byte_len(packet));
    let unsent_bytes = conn.raw.unsent_bytes().saturating_add(held_bytes);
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
    plan_queue(queue, &conn.raw, *entity, lane, batches);
}

fn plan_queue(
    queue: &mut OutboundQueue,
    raw: &RawConnection<Transform>,
    lender: Entity,
    lane: &mut DispatchLane,
    batches: &CrowdBatches,
) {
    let DispatchLane {
        recipients,
        demands,
        ..
    } = lane;
    let translates = raw.profile() != EndpointProfile::NATIVE;
    let chat_head = queue.chat_head();
    queue.plan(|queued| {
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
                raw.add_headed_recipient(&chat_head, body, PacketLife::Dispatch, recipients);
                None
            }
            QueuedPacket::Run(run) => {
                let is_shared =
                    raw.add_run_recipient(&run.records, run.subjects, run.life, recipients);
                (!is_shared).then(|| translation_work(run.count as usize, run.records.len()))
            }
            QueuedPacket::Disconnect { .. } => None,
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
        PacketCost::new(
            added.unwrap_or_default().saturating_add(1),
            batches.byte_len(queued),
        )
    });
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
        Turn::Ready | Turn::Kicked | Turn::Barrier | Turn::Unfinished | Turn::Sent => {
            return true;
        }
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
        let progress = write_queue(*entity, queue, &mut conn.raw, lane, shared);
        queue.count_write(started.elapsed());
        match progress {
            Progress::Drained => queue.finish_write(),
            Progress::Kicked => {
                *turn = Turn::Kicked;
                return;
            }
            Progress::Barrier => {
                *turn = Turn::Barrier;
                return;
            }
            Progress::Waiting => {}
        }
    }
    *turn = send(conn, &mut lane.wakes);
}

enum Progress {
    Drained,
    Kicked,
    Barrier,
    Waiting,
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
        if let Some(QueuedPacket::Disconnect { cause, reason }) = visit.queue.end_with_kick() {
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
        frame_waits_total,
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
        (&mut total.frame_waits_total, frame_waits_total),
        (&mut total.replication_bytes_total, replication_bytes_total),
    ] {
        *total = total.saturating_add(count);
    }
}

fn drop_planned(queue: &mut OutboundQueue, telemetry: &mut BridgeTelemetry) {
    while queue.next_planned().is_some() {
        drop_next(queue, telemetry);
    }
}

fn drop_next(queue: &mut OutboundQueue, telemetry: &mut BridgeTelemetry) {
    if let Some(QueueEntry { packet, .. }) = queue.pop_packet() {
        telemetry.outbound_undelivered_total = telemetry
            .outbound_undelivered_total
            .saturating_add(packet.count() as u64);
    }
}

fn drop_queue(
    queue: &mut OutboundQueue,
    telemetry: &mut BridgeTelemetry,
) -> Option<DisconnectCause> {
    while queue.next_packet().is_some() {
        drop_next(queue, telemetry);
    }
    match queue.end_with_kick() {
        Some(QueuedPacket::Disconnect { cause, .. }) => Some(cause),
        _ => None,
    }
}

fn write_queue(
    entity: Entity,
    queue: &mut OutboundQueue,
    raw: &mut RawConnection<Transform>,
    lane: &mut DispatchLane,
    shared: Shared<'_>,
) -> Progress {
    let Shared { frames, .. } = shared;
    let DispatchLane {
        buffers,
        unpacker,
        blocks,
        written,
        most_written,
        telemetry,
        ..
    } = lane;
    while let Some(queued) = queue.next_planned() {
        trace!(
            conn = ?entity,
            kind = ?queued.kind(),
            "dispatch_encode"
        );
        if let Some(appended) =
            append_shared(queued, queue.chat_head(), raw, frames, buffers, unpacker)
        {
            let used = match appended {
                Ok(SharedAppend::Waits) => return Progress::Waiting,
                Ok(SharedAppend::Appended(used)) => Some(used),
                Err(error) => {
                    warn!(conn = ?entity, "a shared packet could not be queued: {error}");
                    if matches!(error, SendError::Ended(_)) {
                        let failed = queued.count() as u64;
                        telemetry.shared_frame_failures_total =
                            telemetry.shared_frame_failures_total.saturating_add(failed);
                        drop_planned(queue, telemetry);
                        break;
                    }
                    None
                }
            };
            let is_chat = matches!(queued, QueuedPacket::PlayerChat(_)) && used.is_some();
            count_shared(queued, used, telemetry);
            queue.pop_packet();
            if is_chat {
                queue.advance_chat();
            }
            continue;
        }
        let Some(QueueEntry {
            packet: queued,
            cost,
        }) = queue.pop_packet()
        else {
            break;
        };
        if queued.begins_level() {
            raw.fence();
        }
        let appended = match queued {
            QueuedPacket::Payload(payload) => {
                if matches!(payload, PacketPayload::PlayerLogin(_)) {
                    queue.start_play();
                }
                telemetry.packets.count(payload_kind(&payload));
                write_payload(&mut raw.writer(buffers), payload).inspect(|()| {
                    telemetry.encode_calls_total = telemetry.encode_calls_total.saturating_add(1);
                })
            }
            QueuedPacket::Crowd(picks) => {
                count_replicated(cost, telemetry);
                let appended = append_picks(raw, &picks, shared, written, buffers, telemetry);
                *most_written = written.len().max(*most_written);
                appended
            }
            QueuedPacket::Records(chunks) => {
                count_replicated(cost, telemetry);
                chunks.into_iter().try_for_each(|records| {
                    let packets = raw.append_deferred(records, blocks, buffers)?;
                    telemetry
                        .packets
                        .add(PacketKind::Replication, packets as u64);
                    Ok(())
                })
            }
            QueuedPacket::PlayerChat(_)
            | QueuedPacket::Encoded(_)
            | QueuedPacket::Column(_)
            | QueuedPacket::Run(_)
            | QueuedPacket::Disconnect { .. } => Ok(()),
        };
        if let Err(error) = appended {
            warn!(conn = ?entity, "an outbound packet could not be queued: {error}");
            if matches!(error, SendError::Ended(_)) {
                drop_planned(queue, telemetry);
                break;
            }
        }
    }
    match queue.iter().next() {
        None => Progress::Drained,
        Some(QueuedPacket::Disconnect { .. }) => Progress::Kicked,
        Some(_) => Progress::Barrier,
    }
}

fn count_replicated(cost: PacketCost, telemetry: &mut BridgeTelemetry) {
    telemetry.replication_bytes_total = telemetry
        .replication_bytes_total
        .saturating_add(u64::from(cost.bytes));
}

fn append_picks(
    raw: &mut RawConnection<Transform>,
    picks: &CrowdPicks,
    shared: Shared<'_>,
    written: &mut BytesMut,
    buffers: &mut ConnectionBuffers,
    telemetry: &mut BridgeTelemetry,
) -> Result<(), SendError> {
    let Some(batch) = shared.batches.get(picks.batch) else {
        telemetry.outbound_undelivered_total =
            telemetry.outbound_undelivered_total.saturating_add(1);
        return Ok(());
    };
    let source = &batch.table;
    let rows = batch.picks(&picks.picks);
    let packets = raw.append_deferred_with(written, |transform, out| {
        let form = transform.records_form();
        let made = form.and_then(|form| shared.rows.find(&form, picks.batch));
        write_picks(source, rows, made, transform, buffers, out)
    })?;
    telemetry
        .packets
        .add(PacketKind::Replication, packets as u64);
    Ok(())
}

fn append_shared(
    queued: &QueuedPacket,
    chat_head: PacketHead,
    raw: &mut RawConnection<Transform>,
    frames: &BridgeFrames,
    buffers: &mut ConnectionBuffers,
    unpacker: &mut PacketUnpacker,
) -> Option<Result<SharedAppend, SendError>> {
    let appended = match queued {
        QueuedPacket::PlayerChat(body) => raw.append_headed(chat_head, body, frames, buffers),
        QueuedPacket::Encoded(encoded) => raw.append_shared(&encoded.packet, frames, buffers),
        QueuedPacket::Column(packet) => raw.append_packed(packet, frames, buffers, unpacker),
        QueuedPacket::Run(run) => raw.append_run(&run.records, run.subjects, frames, buffers),
        QueuedPacket::Payload(_)
        | QueuedPacket::Records(_)
        | QueuedPacket::Crowd(_)
        | QueuedPacket::Disconnect { .. } => return None,
    };
    Some(appended)
}

fn count_shared(queued: &QueuedPacket, used: Option<FrameUse>, telemetry: &mut BridgeTelemetry) {
    let count = queued.count();
    let packets = count as u64;
    telemetry.packets.add(queued.kind(), packets);
    let Some(used) = used else {
        return;
    };
    let headers = match queued {
        QueuedPacket::Run(_) => count.saturating_mul(RECORD_LENGTH_BYTES),
        _ => 0,
    };
    let bytes = queued.byte_len().saturating_sub(headers) as u64;
    telemetry.shared_appends_total = telemetry.shared_appends_total.saturating_add(packets);
    telemetry.shared_bytes_total = telemetry.shared_bytes_total.saturating_add(bytes);
    let total = match used {
        FrameUse::Unframed => return,
        FrameUse::Framed => &mut telemetry.framed_appends_total,
    };
    *total = total.saturating_add(packets);
}
