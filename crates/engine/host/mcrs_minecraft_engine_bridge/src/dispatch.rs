use std::mem;
use std::task::Poll;
use std::time::Duration;

use bevy_ecs::change_detection::{DetectChanges, Ref};
use bevy_ecs::entity::{Entity, EntityHashSet, EntityIndexSet};
use bevy_ecs::message::{Message, Messages};
use bevy_ecs::query::With;
use bevy_ecs::system::{Commands, Local, ParamSet, Query, Res, ResMut, SystemParam};
use bevy_ecs::world::World;
use bevy_tasks::{AsyncComputeTaskPool, ComputeTaskPool, TaskPool};
use bytes::{Bytes, BytesMut};
use mcrs_minecraft_engine_bus::{CrowdPicks, DisconnectCause, PacketPayload};
use mcrs_minecraft_engine_connection::{
    BridgeTelemetry, ConnectionBuffers, NetworkRuntime, PacketKind, ServerSideConnection, TickWake,
    WakingTask,
};
use mcrs_minecraft_network::{
    EndReason, FrameJobs, FrameMaker, FrameTask, Instant, PlannedFrames, RawConnection, Recipients,
    SendError, SharedAppend, SharedBlocks, TransformLoan, WriterWakes,
};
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
use crate::bridge_queue::OutboundQueue;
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
        queue.has_uncounted()
            || is_joining(state.as_ref())
            || entity.index_u32() % TICKS_PER_SWEEP == turn
    });
    let due = due.map(|(entity, ..)| entity);
    dispatch.pending.visiting.extend(due);
    dispatch.run(players.p1(), commands);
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
}

pub fn dispatch_pending(players: Writers, commands: Commands, mut dispatch: Dispatch) {
    dispatch.run(players, commands);
}

#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct FrameWork {
    pub frames: usize,
    pub run: Duration,
    pub wait: Duration,
}

#[derive(SystemParam)]
pub struct Dispatch<'w, 's> {
    telemetry: ResMut<'w, BridgeTelemetry>,
    pending: ResMut<'w, PendingConnections>,
    frames: ResMut<'w, BridgeFrames>,
    works: Option<ResMut<'w, Messages<FrameWork>>>,
    waker: Option<Res<'w, TickWake>>,
    runtime: Option<Res<'w, NetworkRuntime>>,
    buffers: Local<'s, DispatchBuffers>,
    wakes: Local<'s, Option<WriterWakes>>,
}

impl Dispatch<'_, '_> {
    fn run(&mut self, mut players: Writers<'_, '_>, commands: Commands<'_, '_>) {
        let made = self.take_made_frames();
        let telemetry = &mut *self.telemetry;
        telemetry.shared_frames_total = telemetry.shared_frames_total.saturating_add(made);
        let pending = &mut *self.pending;
        pending.visiting.extend(pending.connections.drain(..));
        pending.visiting.sort_unstable();
        leave_in_order(&mut pending.visiting, &pending.leaving);
        dispatch_listed(
            players.reborrow(),
            pending,
            commands,
            telemetry,
            &mut self.frames,
            &mut self.buffers,
            self.wakes
                .get_or_insert_with(|| writer_wakes(self.runtime.as_deref())),
            self.waker.as_deref(),
        );
        pending.visiting.clear();
        release_batches(&players, pending);
        let PendingConnections {
            leaving, waiting, ..
        } = pending;
        leaving.retain(|connection| waiting.contains_key(connection));
        self.frames.end_dispatch(|connection| {
            Entity::try_from_bits(connection).is_some_and(|entity| waiting.contains_key(&entity))
        });
    }

    fn take_made_frames(&mut self) -> u64 {
        let PendingConnections {
            open_frames,
            waiting,
            visiting,
            ended_sources,
            ..
        } = &mut *self.pending;
        let mut packets = 0u64;
        open_frames.retain_mut(|OpenFrames { sources, task }| {
            let made = match task.poll() {
                Poll::Pending => return true,
                Poll::Ready(made) => made,
            };
            ended_sources.extend_from_slice(sources);
            let Some(made) = made else {
                sources
                    .drain(..)
                    .for_each(|source| self.frames.fail(source));
                return false;
            };
            if let Some(works) = &mut self.works {
                works.write(FrameWork {
                    frames: made.count(),
                    run: made.run,
                    wait: made.wait,
                });
            }
            packets = packets.saturating_add(made.settle(&mut self.frames));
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
        packets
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
        queue.held_batches().for_each(|batch| batches.name(batch));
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
pub(crate) struct DispatchBuffers {
    lanes: Vec<DispatchLane>,
    jobs: FrameJobs<Transform>,
    maker: FrameMaker<Transform>,
    gone: EntityHashSet,
    stopped: EntityIndexSet,
    resumed: EntityIndexSet,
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
}

#[derive(Clone, Copy)]
enum Turn {
    Ready,
    Ended(EndReason),
    Overflow,
    PeerLeft(Option<DisconnectCause>),
    Kicked,
    Unplanned,
    Unfinished,
    Sent,
}

fn dispatch_listed(
    mut players: Writers<'_, '_>,
    pending: &mut PendingConnections,
    mut commands: Commands<'_, '_>,
    telemetry: &mut BridgeTelemetry,
    frames: &mut BridgeFrames,
    buffers: &mut DispatchBuffers,
    wakes: &mut WriterWakes,
    waker: Option<&TickWake>,
) {
    let pool = ComputeTaskPool::try_get().map(|pool| &**pool);
    let lane_count = lane_count(pool);
    buffers.lanes.resize_with(lane_count, DispatchLane::default);
    prepare_listed(
        players.reborrow(),
        pending,
        commands.reborrow(),
        buffers,
        pool,
    );
    for lane in &mut buffers.lanes {
        pending.rows.count(&mut lane.demands);
    }
    make_rows(
        players.reborrow(),
        &mut pending.rows,
        &pending.batches,
        pool,
        lane_count,
    );
    buffers.resumed.clear();
    buffers.resumed.extend(&pending.visiting);
    while !buffers.resumed.is_empty() {
        let made = make_frames(
            players.reborrow(),
            &mut pending.open_frames,
            frames,
            buffers,
            waker,
        );
        telemetry.shared_frames_total = telemetry.shared_frames_total.saturating_add(made);
        write_resumed(
            players.reborrow(),
            pending,
            commands.reborrow(),
            telemetry,
            frames,
            buffers,
            wakes,
            pool,
        );
    }
    for lane in &mut buffers.lanes {
        lane.blocks.clear();
        lane.unpacker = PacketUnpacker::default();
        wakes.absorb(&mut lane.wakes);
        add_telemetry(telemetry, mem::take(&mut lane.telemetry));
    }
    wakes.wake_all();
}

fn prepare_listed(
    players: Writers<'_, '_>,
    pending: &mut PendingConnections,
    mut commands: Commands<'_, '_>,
    buffers: &mut DispatchBuffers,
    pool: Option<&TaskPool>,
) {
    let PendingConnections {
        visiting: listed,
        waiting,
        ..
    } = pending;
    let DispatchBuffers { lanes, gone, .. } = buffers;
    visit_rounds(
        players,
        listed,
        |round| share(pool, round, lanes, |_| VISIT_WORK, prepare),
        |visit| {
            if !settle_prepared(visit, commands.reborrow()) {
                gone.insert(visit.entity);
                waiting.swap_remove(&visit.entity);
            }
        },
    );
    if !gone.is_empty() {
        listed.retain(|connection| !gone.contains(connection));
        gone.clear();
    }
}

fn make_frames(
    mut players: Writers<'_, '_>,
    open_frames: &mut Vec<OpenFrames>,
    frames: &mut BridgeFrames,
    buffers: &mut DispatchBuffers,
    waker: Option<&TickWake>,
) -> u64 {
    let DispatchBuffers {
        lanes, jobs, maker, ..
    } = buffers;
    for lane in lanes {
        frames.count(&mut lane.recipients);
    }
    jobs.plan(frames);
    make_at_once(players.reborrow(), jobs, maker);
    let mut made = jobs.settle(frames);
    let threads = AsyncComputeTaskPool::try_get().map_or(1, |pool| pool.thread_num());
    for mut planned in jobs.tasks(threads) {
        lend_clones(players.reborrow(), &mut planned.task);
        made = made.saturating_add(spawn(planned, waker, open_frames, frames));
    }
    made
}

fn write_resumed(
    players: Writers<'_, '_>,
    pending: &mut PendingConnections,
    mut commands: Commands<'_, '_>,
    telemetry: &mut BridgeTelemetry,
    frames: &BridgeFrames,
    buffers: &mut DispatchBuffers,
    wakes: &mut WriterWakes,
    pool: Option<&TaskPool>,
) {
    let PendingConnections {
        connections: left_behind,
        waiting,
        rows,
        batches,
        ..
    } = pending;
    let DispatchBuffers {
        lanes,
        stopped,
        resumed,
        ..
    } = buffers;
    let shared = Shared {
        frames,
        batches,
        rows,
    };
    let work_of = |visit: &Visit<'_>| visit.queue.work().saturating_add(1);
    visit_rounds(
        players,
        resumed,
        |round| {
            share(pool, round, lanes, work_of, |visit, lane| {
                write(visit, lane, shared);
            });
        },
        |visit| {
            if matches!(visit.turn, Turn::Unplanned) {
                stopped.insert(visit.entity);
                return;
            }
            if settle_written(visit, commands.reborrow(), wakes) {
                left_behind.push(visit.entity);
            }
            let Some(source) = visit.queue.waits_for() else {
                waiting.swap_remove(&visit.entity);
                return;
            };
            if waiting.insert(visit.entity, source) != Some(source) {
                telemetry.frame_waits_total = telemetry.frame_waits_total.saturating_add(1);
            }
        },
    );
    resumed.clear();
    mem::swap(stopped, resumed);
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

fn make_at_once(
    mut players: Writers<'_, '_>,
    jobs: &mut FrameJobs<Transform>,
    maker: &mut FrameMaker<Transform>,
) {
    for job in jobs.at_once() {
        let lender = Entity::try_from_bits(job.lender());
        if let Some(Ok((.., mut conn))) = lender.map(|lender| players.get_mut(lender)) {
            conn.raw.make_frame(job, maker);
        }
    }
}

fn lend_clones(players: Writers<'_, '_>, task: &mut FrameTask<Transform>) {
    for (lender, transform) in task.transforms() {
        let lender = Entity::try_from_bits(lender);
        if let Some(Ok((.., conn))) = lender.map(|lender| players.get(lender)) {
            *transform = Some(conn.raw.clone_transform());
        }
    }
}

fn spawn(
    planned: PlannedFrames<Transform>,
    waker: Option<&TickWake>,
    open_frames: &mut Vec<OpenFrames>,
    frames: &mut BridgeFrames,
) -> u64 {
    let PlannedFrames { sources, task } = planned;
    let run = move || task.run();
    let spawned = match waker {
        Some(waker) => WakingTask::spawn(waker.muxer_waker(), run),
        None => Err(run),
    };
    match spawned {
        Ok(task) => {
            open_frames.push(OpenFrames { sources, task });
            0
        }
        Err(run) => run().settle(frames),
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
    } = visit;
    if let Some(end) = conn.raw.end() {
        *turn = Turn::Ended(end);
        return;
    }
    conn.raw.flush_unsent_deferred(&mut lane.wakes);
    let unsent_bytes = conn.raw.unsent_bytes().saturating_add(queue.held_bytes());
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
    count_recipients(
        queue,
        &conn.raw,
        *entity,
        &mut lane.recipients,
        &mut lane.demands,
    );
}

fn count_recipients(
    queue: &mut OutboundQueue,
    raw: &RawConnection<Transform>,
    lender: Entity,
    recipients: &mut Recipients<Transform>,
    demands: &mut RowDemands,
) {
    let translates = raw.profile() != EndpointProfile::NATIVE;
    let chat_head = queue.chat_head();
    queue.count_new(|queued| {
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
            QueuedPacket::Disconnect { .. } => return None,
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
        Some(added.unwrap_or_default().saturating_add(1))
    });
}

fn count_columns(
    queue: &OutboundQueue,
    raw: &RawConnection<Transform>,
    lender: Entity,
    recipients: &mut Recipients<Transform>,
    frames: &BridgeFrames,
) {
    recipients.visit(lender.to_bits());
    for queued in queue.iter() {
        if let QueuedPacket::Column(packet) = queued
            && raw.is_unplanned(packet, frames)
        {
            raw.add_packed_recipient(packet, recipients);
        }
    }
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
        Turn::Ready | Turn::Kicked | Turn::Unplanned | Turn::Unfinished | Turn::Sent => {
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
            Progress::Unplanned => {
                let recipients = &mut lane.recipients;
                count_columns(queue, &conn.raw, *entity, recipients, shared.frames);
                *turn = Turn::Unplanned;
                return;
            }
            Progress::Waiting => {
                queue.hold_behind_frame(|packet| held_bytes(packet, shared.batches));
            }
        }
    }
    *turn = send(conn, &mut lane.wakes);
}

enum Progress {
    Drained,
    Kicked,
    Unplanned,
    Waiting,
}

fn held_bytes(packet: &QueuedPacket, batches: &CrowdBatches) -> usize {
    match packet {
        QueuedPacket::Records(chunks) => chunks.iter().map(Bytes::len).sum(),
        QueuedPacket::PlayerChat(body) => body.len(),
        QueuedPacket::Crowd(CrowdPicks { batch, picks }) => {
            let batch = batches.get(*batch);
            let rows =
                batch.map(|batch| batch.picks(picks).iter().map(|&row| batch.table.row(row)));
            rows.into_iter().flatten().map(<[u8]>::len).sum()
        }
        _ => packet.byte_len(),
    }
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

fn drop_queue(
    queue: &mut OutboundQueue,
    telemetry: &mut BridgeTelemetry,
) -> Option<DisconnectCause> {
    while let Some(packet) = queue.pop_packet() {
        telemetry.outbound_undelivered_total = telemetry
            .outbound_undelivered_total
            .saturating_add(packet.count() as u64);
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
        telemetry,
        ..
    } = lane;
    while let Some(queued) = queue.next_packet() {
        trace!(
            conn = ?entity,
            kind = ?queued.kind(),
            "dispatch_encode"
        );
        if let Some(appended) =
            append_shared(queued, queue.chat_head(), raw, frames, buffers, unpacker)
        {
            match appended {
                Ok(SharedAppend::Making) => return Progress::Waiting,
                Ok(SharedAppend::Unplanned) => return Progress::Unplanned,
                _ => {}
            }
            let is_chat = matches!(queued, QueuedPacket::PlayerChat(_)) && appended.is_ok();
            count_shared(entity, queued, appended, telemetry);
            queue.pop_packet();
            if is_chat {
                queue.advance_chat();
            }
            continue;
        }
        let Some(queued) = queue.pop_packet() else {
            break;
        };
        match queued {
            QueuedPacket::Payload(payload) => {
                if matches!(
                    payload,
                    PacketPayload::Respawn(_) | PacketPayload::PlayerLogin(_)
                ) {
                    raw.fence();
                }
                if matches!(payload, PacketPayload::PlayerLogin(_)) {
                    queue.start_play();
                }
                telemetry.packets.count(payload_kind(&payload));
                if let Err(error) = write_payload(&mut raw.writer(buffers), payload) {
                    warn!(conn = ?entity, "an outbound packet did not encode: {error:#}");
                } else {
                    telemetry.encode_calls_total = telemetry.encode_calls_total.saturating_add(1);
                }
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
            QueuedPacket::PlayerChat(_)
            | QueuedPacket::Encoded(_)
            | QueuedPacket::Column(_)
            | QueuedPacket::Run(_)
            | QueuedPacket::Disconnect { .. } => {}
        }
    }
    if queue.is_empty() {
        Progress::Drained
    } else {
        Progress::Kicked
    }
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

fn count_shared(
    entity: Entity,
    queued: &QueuedPacket,
    appended: Result<SharedAppend, SendError>,
    telemetry: &mut BridgeTelemetry,
) {
    let count = queued.count();
    let packets = count as u64;
    telemetry.packets.add(queued.kind(), packets);
    let bytes = match queued {
        QueuedPacket::PlayerChat(body) => body.len(),
        QueuedPacket::Run(run) => {
            let headers = count.saturating_mul(RECORD_LENGTH_BYTES);
            run.records.len().saturating_sub(headers)
        }
        _ => queued.byte_len(),
    };
    match appended {
        Ok(append) => count_append(append, packets, bytes as u64, telemetry),
        Err(error) => {
            warn!(conn = ?entity, "a shared packet could not be queued: {error}");
        }
    }
}

fn count_append(append: SharedAppend, packets: u64, bytes: u64, telemetry: &mut BridgeTelemetry) {
    telemetry.shared_appends_total = telemetry.shared_appends_total.saturating_add(packets);
    telemetry.shared_bytes_total = telemetry.shared_bytes_total.saturating_add(bytes);
    match append {
        SharedAppend::Unframed | SharedAppend::Making | SharedAppend::Unplanned => {}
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
