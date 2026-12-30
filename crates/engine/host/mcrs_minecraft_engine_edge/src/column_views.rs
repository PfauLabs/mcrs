use std::collections::hash_map::Entry;
use std::collections::{BTreeMap, VecDeque};
use std::iter;
use std::mem;

use bevy_ecs::entity::Entity;
use bevy_math::DVec3;
use mcrs_engine_muxer::{ChunkStream, StreamNeed, StreamVersion};
use mcrs_engine_tile_delta::ViewerId;
use mcrs_minecraft_engine_column_lifecycle::MAX_SPAWNS_PER_TICK;
use mcrs_minecraft_engine_session::{ChunkTrackingView, PlayerSession, VIEW_MARGIN};
use mcrs_minecraft_numeric::{Itself, OnEqual, SortedVec, clear_scratch, kept_capacity};
use mcrs_minecraft_protocol::bytes::Bytes;
use mcrs_minecraft_protocol::frame::FrameError;
use mcrs_minecraft_protocol::{PackedPacket, VarInt};
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundBlockChangedAck, ClientboundChunkBatchFinished, ClientboundChunkBatchStart,
    ClientboundChunkCacheRadius, ClientboundForgetLevelChunk, ClientboundPing,
    ClientboundSetChunkCacheCenter,
};
use mcrs_voxel::ColumnPos;
use rustc_hash::{FxHashMap, FxHashSet};
use smallvec::SmallVec;
use tracing::warn;

use crate::batch_pacing::BatchPacing;
use crate::edge_stats::EdgeStats;
use crate::link_window::{LinkWindow, Sent};
use mcrs_minecraft_engine_bridge::{ReleasedPart, SceneryPlace, SceneryRelease, SceneryReport};
use mcrs_minecraft_engine_bus::{
    BlockActionAck, ColumnAudience, ColumnChange, ColumnRequest, ColumnVersion,
    OutboundPlayerPacket, PacketPayload, PacketTarget, PlayerView, SubscriptionId, ViewerPosition,
    to,
};

const SCENERY_PING: i32 = 0x5CE4_0000;

const PING_TICK_MASK: i32 = 0xFFFF;

pub(crate) fn is_scenery_ping(id: i32) -> bool {
    id & !PING_TICK_MASK == SCENERY_PING
}

fn scenery_ping(tick: u32) -> i32 {
    SCENERY_PING | (tick.cast_signed() & PING_TICK_MASK)
}

fn ping_tick(id: i32, now: u32) -> u32 {
    let age = now.wrapping_sub(id.cast_unsigned()) & PING_TICK_MASK.cast_unsigned();
    now.wrapping_sub(age)
}

const NEAR_COLUMNS: u32 = 2;

const MAX_WAIT_TICKS: u32 = 100;

const MAX_BATCH_BYTES: usize = 4 * mcrs_minecraft_network::MAX_QUEUED_BYTES_PER_SOCKET;

const VERSION_LIFE_TICKS: u64 = 600;

const MAX_VERSION_BYTES: usize = 64 * 1024 * 1024;

#[derive(Default)]
pub(crate) struct UnpackedColumns {
    pub(crate) publications: Vec<Publication>,
    pub(crate) packets: Vec<Bytes>,
}

#[derive(Default)]
pub struct ColumnViews {
    players: FxHashMap<PlayerSession, Box<PlayerColumns>>,
    centers: ViewCenters,
    feeds: Feeds,
    requests: FxHashMap<Entity, Vec<ColumnRequest>>,
    sessions: Vec<PlayerSession>,
    nearest: Vec<ColumnPos>,
    picks: Picks,
    window: LinkWindow,
    joins: BTreeMap<u32, Join>,
    releases: Vec<SceneryRelease>,
    closed: SortedVec<ViewerId, Itself>,
    left: FxHashMap<DimColumn, usize>,
    changes: Vec<DimChange>,
    acks: Vec<BlockActionAck>,
}

struct Join {
    number: u32,
    since: u32,
    held: Vec<HeldScenery>,
    awaits_ping: bool,
}

struct HeldScenery {
    place: SceneryPlace,
    bytes: usize,
}

impl Join {
    fn new(number: u32, since: u32) -> Self {
        Self {
            number,
            since,
            held: Vec::new(),
            awaits_ping: false,
        }
    }

    fn hold(&mut self, place: SceneryPlace, bytes: usize) {
        match self.held.iter_mut().find(|held| held.place == place) {
            Some(held) => held.bytes = held.bytes.saturating_add(bytes),
            None => self.held.push(HeldScenery { place, bytes }),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Turn {
    Near,
    NearMaps,
    Far,
    FarMaps,
}

struct DimChange {
    at: DimColumn,
    change: ColumnChange,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DimRequests {
    pub dim: Entity,
    pub requests: Vec<ColumnRequest>,
}

fn viewer(session: PlayerSession) -> ViewerId {
    ViewerId(session.0)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct DimColumn {
    dim: Entity,
    column: ColumnPos,
}

#[derive(Default)]
struct Feed {
    stream: ChunkStream<PackedPacket, ColumnChange>,
    subscription: SubscriptionId,
}

impl Feed {
    fn change<R>(
        &mut self,
        bytes: &mut usize,
        change: impl FnOnce(&mut ChunkStream<PackedPacket, ColumnChange>) -> R,
    ) -> R {
        let before = self.stream.version_len();
        let result = change(&mut self.stream);
        *bytes = bytes
            .saturating_sub(before)
            .saturating_add(self.stream.version_len());
        result
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Publication {
    at: DimColumn,
    serial: u64,
    tick: u64,
}

#[derive(Default)]
struct Feeds {
    streams: FxHashMap<DimColumn, Feed>,
    ages: VecDeque<Publication>,
    bytes: usize,
    serial: u64,
    now: u64,
}

impl Feeds {
    fn get(&self, at: DimColumn) -> Option<&ChunkStream<PackedPacket, ColumnChange>> {
        self.streams.get(&at).map(|feed| &feed.stream)
    }

    fn open(&mut self, at: DimColumn) {
        if let Entry::Vacant(vacant) = self.streams.entry(at) {
            self.serial = self.serial.wrapping_add(1);
            vacant.insert(Feed {
                subscription: SubscriptionId(self.serial),
                ..Feed::default()
            });
        }
    }

    fn subscription(&self, at: DimColumn) -> Option<SubscriptionId> {
        self.streams.get(&at).map(|feed| feed.subscription)
    }

    fn update<R>(
        &mut self,
        at: DimColumn,
        change: impl FnOnce(&mut ChunkStream<PackedPacket, ColumnChange>) -> R,
    ) -> Option<R> {
        let feed = self.streams.get_mut(&at)?;
        Some(feed.change(&mut self.bytes, change))
    }

    fn begin(
        &mut self,
        at: DimColumn,
        subscription: SubscriptionId,
        unpacked_len: usize,
    ) -> Option<Publication> {
        let feed = self
            .streams
            .get_mut(&at)
            .filter(|feed| feed.subscription == subscription)?;
        let serial = self.serial.wrapping_add(1);
        if !feed.change(&mut self.bytes, |stream| stream.begin(serial, unpacked_len)) {
            return None;
        }
        self.serial = serial;
        let publication = Publication {
            at,
            serial,
            tick: self.now,
        };
        self.ages.push_back(publication);
        Some(publication)
    }

    fn hand_over(
        &mut self,
        at: DimColumn,
        viewer: ViewerId,
        send: impl FnOnce(&PackedPacket, &StreamVersion<PackedPacket, ColumnChange>),
    ) -> bool {
        self.update(at, |stream| stream.hand_over(viewer, send)) == Some(true)
    }

    fn remove(&mut self, at: DimColumn) {
        if let Some(feed) = self.streams.remove(&at) {
            self.bytes = self.bytes.saturating_sub(feed.stream.version_len());
        }
    }

    fn remove_dim(&mut self, dim: Entity) {
        let bytes = &mut self.bytes;
        self.streams.retain(|at, feed| {
            let stays = at.dim != dim;
            if !stays {
                *bytes = bytes.saturating_sub(feed.stream.version_len());
            }
            stays
        });
    }

    fn sweep(&mut self) {
        self.now = self.now.wrapping_add(1);
        let mut waited = 0usize;
        while let Some(&Publication { at, serial, tick }) = self.ages.get(waited) {
            let aged = self.now.wrapping_sub(tick) >= VERSION_LIFE_TICKS;
            if !aged && self.bytes <= MAX_VERSION_BYTES {
                return;
            }
            let is_waited = self
                .get(at)
                .filter(|stream| stream.has_version(serial))
                .map(ChunkStream::is_waited);
            if is_waited == Some(true) {
                waited = waited.saturating_add(1);
                continue;
            }
            self.ages.remove(waited);
            if is_waited == Some(false) {
                self.update(at, ChunkStream::evict);
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct ViewCenter {
    dim: Entity,
    column: ColumnPos,
    distance: u8,
    queue: ViewQueue,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum ViewQueue {
    Empty,
    Filled,
}

impl ViewCenter {
    fn reaches(&self, column: ColumnPos) -> bool {
        let distance = u32::from(self.distance);
        column.x.abs_diff(self.column.x) <= distance && column.z.abs_diff(self.column.z) <= distance
    }
}

#[derive(Default)]
struct ViewCenters {
    viewers: BTreeMap<ViewCenter, SortedVec<ViewerId, Itself>>,
    widest: u8,
}

impl ViewCenters {
    fn insert(&mut self, session: PlayerSession, center: ViewCenter) {
        self.viewers
            .entry(center)
            .or_default()
            .insert(viewer(session), OnEqual::Keep);
        self.widest = self.widest.max(center.distance);
    }

    fn remove(&mut self, session: PlayerSession, center: ViewCenter) {
        if let Some(viewers) = self.viewers.get_mut(&center) {
            viewers.remove(&viewer(session));
            viewers.release_spare();
            if viewers.is_empty() {
                self.viewers.remove(&center);
            }
        }
        if self.viewers.is_empty() {
            self.widest = 0;
        }
    }

    fn replace(&mut self, session: PlayerSession, old: ViewCenter, new: ViewCenter) {
        if old != new {
            self.remove(session, old);
            self.insert(session, new);
        }
    }

    fn reaching(&self, at: DimColumn) -> impl Iterator<Item = (ViewCenter, &[ViewerId])> {
        let DimColumn { dim, column } = at;
        let reach = i32::from(self.widest);
        let first_z = column.z.saturating_sub(reach);
        let last_z = column.z.saturating_add(reach);
        let last_x = column.x.saturating_add(reach);
        let row = move |x, z| ViewCenter {
            dim,
            column: ColumnPos::new(x, z),
            distance: 0,
            queue: ViewQueue::Empty,
        };
        let mut centers = self
            .viewers
            .range(row(column.x.saturating_sub(reach), first_z)..);
        iter::from_fn(move || {
            loop {
                let (&center, viewers) = centers.next()?;
                let ColumnPos { x, z } = center.column;
                if center.dim != dim || x > last_x {
                    return None;
                }
                if z < first_z {
                    centers = self.viewers.range(row(x, first_z)..);
                } else if z > last_z {
                    centers = self.viewers.range(row(x.checked_add(1)?, first_z)..);
                } else if center.reaches(column) {
                    return Some((center, &**viewers));
                }
            }
        })
    }
}

struct PlayerColumns {
    dim: Entity,
    view: ChunkTrackingView,
    position: Option<DVec3>,
    queued: FxHashSet<ColumnPos>,
    wanted: FxHashSet<ColumnPos>,
    pacing: BatchPacing,
    window_wait: u32,
    answered_scenery: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ColumnState {
    Queued,
    Wanted,
    Sent,
}

impl PlayerColumns {
    fn new(dim: Entity, view: ChunkTrackingView) -> Self {
        Self {
            dim,
            view,
            position: None,
            queued: FxHashSet::default(),
            wanted: FxHashSet::default(),
            pacing: BatchPacing::default(),
            window_wait: 0,
            answered_scenery: None,
        }
    }

    fn view_center(&self) -> ViewCenter {
        ViewCenter {
            dim: self.dim,
            column: self.view.center,
            distance: self.view.distance,
            queue: if self.queued.is_empty() {
                ViewQueue::Empty
            } else {
                ViewQueue::Filled
            },
        }
    }

    fn state(&self, column: ColumnPos) -> Option<ColumnState> {
        if !self.view.reaches(column, 0) {
            None
        } else if self.queued.contains(&column) {
            Some(ColumnState::Queued)
        } else if self.wanted.contains(&column) {
            Some(ColumnState::Wanted)
        } else {
            Some(ColumnState::Sent)
        }
    }

    fn leave_view(&mut self, column: ColumnPos) -> ColumnState {
        if take_out(&mut self.queued, column) {
            ColumnState::Queued
        } else if take_out(&mut self.wanted, column) {
            ColumnState::Wanted
        } else {
            ColumnState::Sent
        }
    }

    fn is_near(&self, column: ColumnPos) -> bool {
        let center = self.center();
        column.x.abs_diff(center.x) <= NEAR_COLUMNS && column.z.abs_diff(center.z) <= NEAR_COLUMNS
    }

    fn is_view_sent(&self) -> bool {
        self.queued.is_empty() && self.wanted.is_empty()
    }

    fn is_answered(&self, sent: Sent, tick: u32) -> bool {
        match sent {
            Sent::Columns(batch) => self.pacing.is_answered(batch),
            Sent::Scenery => self
                .answered_scenery
                .is_some_and(|answered| answered.wrapping_sub(tick) <= u32::MAX / 2),
        }
    }

    fn are_near_columns_sent(&self) -> bool {
        let mut waiting = self.queued.iter().chain(&self.wanted);
        !waiting.any(|&column| self.is_near(column))
    }

    fn scenery_turn(&self, place: SceneryPlace) -> Option<Turn> {
        let (column, near, far) = match place {
            SceneryPlace::Column(column) => (column, Turn::Near, Turn::Far),
            SceneryPlace::Map(Some(column)) => (column, Turn::NearMaps, Turn::FarMaps),
            SceneryPlace::Map(None) => {
                return self.are_near_columns_sent().then_some(Turn::NearMaps);
            }
            SceneryPlace::AfterView => return None,
        };
        match self.state(column) {
            Some(ColumnState::Queued | ColumnState::Wanted) => None,
            Some(ColumnState::Sent) if self.is_near(column) => Some(near),
            Some(ColumnState::Sent) | None => Some(far),
        }
    }

    fn center(&self) -> ColumnPos {
        self.view.center
    }

    fn raise_budget(&self) -> usize {
        let rows = usize::try_from(self.view.section_rows).unwrap_or(1).max(1);
        (MAX_SPAWNS_PER_TICK / rows).max(1)
    }
}

fn take_out(columns: &mut FxHashSet<ColumnPos>, column: ColumnPos) -> bool {
    let held = columns.remove(&column);
    if held && columns.is_empty() {
        *columns = FxHashSet::default();
    }
    held
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Limit {
    Unlimited,
    Window { ticks: u32 },
}

struct Picked {
    session: PlayerSession,
    at: DimColumn,
}

#[derive(Default)]
struct Picks {
    near: Vec<Picked>,
    late: Vec<Picked>,
    far: Vec<Picked>,
}

impl ColumnViews {
    #[cfg(any(test, feature = "world-access"))]
    #[must_use]
    pub fn holds(&self, session: PlayerSession, column: ColumnPos) -> bool {
        self.players
            .get(&session)
            .is_some_and(|player| player.state(column) == Some(ColumnState::Sent))
    }

    #[cfg(feature = "world-access")]
    #[must_use]
    pub fn view(&self, session: PlayerSession) -> Option<ChunkTrackingView> {
        self.players.get(&session).map(|player| player.view)
    }

    pub(crate) fn stats(&self) -> EdgeStats {
        EdgeStats {
            viewers: self.players.len(),
            queued_columns: self
                .players
                .values()
                .map(|player| player.queued.len())
                .sum(),
            awaited_columns: self
                .players
                .values()
                .map(|player| player.wanted.len())
                .sum(),
            streams: self.feeds.streams.len(),
            versions: self
                .feeds
                .streams
                .values()
                .filter(|feed| feed.stream.version_len() > 0)
                .count(),
            version_bytes: self.feeds.bytes,
        }
    }

    pub(crate) fn acknowledge_batch(
        &mut self,
        session: PlayerSession,
        desired_columns_per_tick: f32,
    ) {
        if let Some(player) = self.players.get_mut(&session) {
            player.pacing.acknowledge(desired_columns_per_tick);
        }
    }

    pub(crate) fn acknowledge_scenery(&mut self, session: PlayerSession, ping: i32) {
        if let Some(player) = self.players.get_mut(&session) {
            player.answered_scenery = Some(ping_tick(ping, self.window.now()));
        }
    }

    pub(crate) fn take_report(&mut self, session: PlayerSession, report: SceneryReport) {
        match report {
            SceneryReport::Joined { join } => {
                let join = Join::new(join, self.window.now());
                self.joins.insert(session.0, join);
            }
            SceneryReport::Held { place, bytes } => {
                if let Some(join) = self.joins.get_mut(&session.0) {
                    join.hold(place, bytes);
                }
            }
        }
    }

    fn release_scenery(&mut self, turn: Turn, blocked: &FxHashSet<PlayerSession>) {
        for (&session, join) in &mut self.joins {
            let session = PlayerSession(session);
            let Some(player) = self.players.get(&session) else {
                continue;
            };
            if blocked.contains(&session) {
                continue;
            }
            join.held.retain(|&HeldScenery { place, bytes }| {
                if self.window.room() == 0 || player.scenery_turn(place) != Some(turn) {
                    return true;
                }
                self.releases.push(SceneryRelease {
                    session,
                    join: join.number,
                    part: ReleasedPart::Place(place),
                });
                self.window.sent(session, Sent::Scenery, bytes);
                join.awaits_ping = true;
                false
            });
        }
    }

    fn end_joins(&mut self, blocked: &FxHashSet<PlayerSession>) {
        let now = self.window.now();
        self.joins.retain(|&session, join| {
            let session = PlayerSession(session);
            let number = join.number;
            let mut release = |part| {
                self.releases.push(SceneryRelease {
                    session,
                    join: number,
                    part,
                });
            };
            let player = self
                .players
                .get(&session)
                .filter(|_| !blocked.contains(&session));
            let has_view = player.is_some_and(|player| player.is_view_sent());
            let has_room = join.held.is_empty() || self.window.room() > 0;
            let ends = has_view && has_room || now.wrapping_sub(join.since) >= MAX_WAIT_TICKS;
            if ends {
                release(ReleasedPart::All);
            }
            if player.is_some() {
                if ends && !join.held.is_empty() {
                    let bytes = join.held.iter().map(|held| held.bytes).sum();
                    self.window.sent(session, Sent::Scenery, bytes);
                    join.awaits_ping = true;
                }
                if mem::take(&mut join.awaits_ping) {
                    release(ReleasedPart::Ping(ClientboundPing {
                        id: scenery_ping(now),
                    }));
                }
            }
            !ends
        });
    }

    pub(crate) fn take_releases(&mut self) -> Vec<SceneryRelease> {
        mem::take(&mut self.releases)
    }

    fn request(&mut self, dim: Entity, request: ColumnRequest) {
        self.requests.entry(dim).or_default().push(request);
    }

    fn need(&mut self, at: DimColumn, need: StreamNeed) {
        match need {
            StreamNeed::Nothing => {}
            StreamNeed::Version => {
                if let Some(subscription) = self.feeds.subscription(at) {
                    let column = at.column;
                    self.request(
                        at.dim,
                        ColumnRequest::Want {
                            column,
                            subscription,
                        },
                    );
                }
            }
            StreamNeed::Drop => {
                self.feeds.remove(at);
                self.request(at.dim, ColumnRequest::Drop(at.column));
            }
        }
    }

    fn change_stream(
        &mut self,
        at: DimColumn,
        change: impl FnOnce(&mut ChunkStream<PackedPacket, ColumnChange>) -> StreamNeed,
    ) {
        if let Some(need) = self.feeds.update(at, change) {
            self.need(at, need);
        }
    }

    fn leave(&mut self, session: PlayerSession, at: DimColumn) {
        self.change_stream(at, |stream| stream.leave(viewer(session)));
    }

    fn close(&mut self, session: PlayerSession) {
        let Some(player) = self.players.remove(&session) else {
            return;
        };
        let dim = player.dim;
        self.centers.remove(session, player.view_center());
        player.view.each_column(|column| {
            let state = player.state(column);
            if state != Some(ColumnState::Queued) {
                let holders = self.left.entry(DimColumn { dim, column }).or_default();
                *holders = holders.saturating_add(usize::from(state == Some(ColumnState::Sent)));
            }
        });
        self.closed.insert(viewer(session), OnEqual::Keep);
    }

    fn leave_closed(&mut self) {
        if self.closed.is_empty() {
            return;
        }
        let closed = mem::take(&mut self.closed);
        self.window
            .forget(|session| closed.contains(&viewer(session)));
        let mut left = mem::take(&mut self.left);
        for (at, holders) in left.drain() {
            self.change_stream(at, |stream| stream.leave_all(&closed, holders));
        }
        self.left = left;
        let kept = kept_capacity(self.players.len(), self.players.capacity());
        self.players.shrink_to(kept);
    }

    pub(crate) fn close_dim(&mut self, dim: Entity) {
        let closed = &mut self.closed;
        let centers = &mut self.centers;
        self.players.retain(|&session, player| {
            let stays = player.dim != dim;
            if !stays {
                centers.remove(session, player.view_center());
                closed.insert(viewer(session), OnEqual::Keep);
            }
            stays
        });
        self.feeds.remove_dim(dim);
        self.requests.remove(&dim);
        self.leave_closed();
    }

    fn apply_view(
        &mut self,
        dim: Entity,
        reported: PlayerView,
        out: &mut Vec<OutboundPlayerPacket>,
    ) {
        let PlayerView { session, view } = reported;
        let current = self.players.get(&session).map(|player| player.dim);
        let Some(view) = view else {
            if current == Some(dim) {
                self.close(session);
            }
            return;
        };
        if current.is_some_and(|current| current != dim) {
            self.close(session);
        }
        let Some(player) = self.players.get_mut(&session) else {
            send_cache_view(None, view, session, out);
            let mut player = Box::new(PlayerColumns::new(dim, view));
            view.each_column(|column| {
                player.queued.insert(column);
            });
            self.centers.insert(session, player.view_center());
            self.players.insert(session, player);
            return;
        };
        let old = player.view;
        if old == view {
            return;
        }
        send_cache_view(Some(old), view, session, out);
        let old_center = player.view_center();
        player.view = view;
        let mut left = Vec::new();
        ChunkTrackingView::diff_columns(
            &old,
            &view,
            |column| {
                player.queued.insert(column);
            },
            |column| left.push(column),
        );
        for column in left {
            let Some(player) = self.players.get_mut(&session) else {
                return;
            };
            let previous = player.leave_view(column);
            if previous == ColumnState::Sent {
                out.push(to(
                    session,
                    PacketPayload::ChunkUnload(ClientboundForgetLevelChunk {
                        x: column.x,
                        z: column.z,
                    }),
                ));
            }
            if previous != ColumnState::Queued {
                self.leave(session, DimColumn { dim, column });
            }
        }
        if let Some(player) = self.players.get(&session) {
            let center = player.view_center();
            self.centers.replace(session, old_center, center);
        }
    }

    fn take_version(
        &mut self,
        dim: Entity,
        version: ColumnVersion,
        unpacked: &mut UnpackedColumns,
    ) {
        let at = DimColumn {
            dim,
            column: version.column,
        };
        let unpacked_len = version.packet.len();
        let publication = self.feeds.begin(at, version.subscription, unpacked_len);
        if let Some(publication) = publication {
            unpacked.publications.push(publication);
            unpacked.packets.push(version.packet);
        }
    }

    pub(crate) fn take_packed(
        &mut self,
        publications: Vec<Publication>,
        packed: Vec<Result<PackedPacket, FrameError>>,
    ) {
        let mut packed = packed.into_iter();
        for Publication { at, serial, .. } in publications {
            let packet = packed.next().and_then(|packet| {
                let DimColumn { column, .. } = at;
                packet
                    .inspect_err(|err| {
                        warn!(
                            %err,
                            col_x = column.x,
                            col_z = column.z,
                            "packing a column for the wire"
                        );
                    })
                    .ok()
            });
            self.change_stream(at, |stream| match packet {
                Some(packet) => {
                    let held_len = packet.bytes().len();
                    stream.fill(serial, packet, held_len);
                    StreamNeed::Nothing
                }
                None => stream.fail(serial),
            });
        }
    }

    fn take_change(&mut self, dim: Entity, change: ColumnChange) {
        let at = DimColumn {
            dim,
            column: change.column,
        };
        if change.audience.is_logged() {
            self.change_stream(at, |stream| stream.log(&change, logged_bytes(&change)));
        }
        if !matches!(change.audience, ColumnAudience::Newcomers) {
            self.changes.push(DimChange { at, change });
        }
    }

    pub(crate) fn take_changes(&mut self, out: &mut Vec<OutboundPlayerPacket>) {
        let mut changes = mem::take(&mut self.changes);
        for DimChange { at, change } in changes.drain(..) {
            self.send_change(at, change, out);
        }
        self.changes = changes;
        out.extend(self.acks.drain(..).map(|ack| {
            to(
                ack.session,
                PacketPayload::BlockChangedAck(ClientboundBlockChangedAck {
                    sequence: VarInt(ack.sequence),
                }),
            )
        }));
    }

    fn send_change(
        &self,
        at: DimColumn,
        change: ColumnChange,
        out: &mut Vec<OutboundPlayerPacket>,
    ) {
        let Some(stream) = self.feeds.get(at).filter(|stream| stream.holders() > 0) else {
            return;
        };
        let players = &self.players;
        let is_waited = stream.is_waited();
        let mut recipients: SmallVec<[PlayerSession; 2]> = SmallVec::new();
        for (center, viewers) in self.centers.reaching(at) {
            let queues = |session: PlayerSession| {
                center.queue == ViewQueue::Filled
                    && players
                        .get(&session)
                        .is_some_and(|player| player.queued.contains(&at.column))
            };
            let holds = |&viewer: &ViewerId| {
                let session = PlayerSession(viewer.0);
                !(is_waited && stream.awaits(viewer))
                    && !queues(session)
                    && change.audience.reaches(session, || {
                        players.get(&session).and_then(|player| player.position)
                    })
            };
            for holders in viewers.split(|viewer| !holds(viewer)) {
                recipients.extend(
                    holders
                        .iter()
                        .map(|&ViewerId(session)| PlayerSession(session)),
                );
            }
        }
        recipients.sort_unstable_by_key(|session| session.0);
        if !recipients.is_empty() {
            out.push(OutboundPlayerPacket {
                target: PacketTarget::PlayerSet(recipients),
                data: change.payload,
            });
        }
    }

    pub(crate) fn take_dim(
        &mut self,
        dim: Entity,
        published: DimColumns,
        views_out: &mut Vec<OutboundPlayerPacket>,
    ) -> UnpackedColumns {
        let DimColumns {
            views,
            versions,
            changes,
            positions,
            acks,
        } = published;
        for view in views {
            self.apply_view(dim, view, views_out);
        }
        self.leave_closed();
        for ViewerPosition { session, position } in positions {
            if let Some(player) = self.players.get_mut(&session) {
                player.position = Some(position);
            }
        }
        let mut unpacked = UnpackedColumns::default();
        for version in versions {
            self.take_version(dim, version, &mut unpacked);
        }
        for change in changes {
            self.take_change(dim, change);
        }
        self.acks.extend(acks);
        unpacked
    }

    pub(crate) fn begin_ticks(&mut self, blocked: &FxHashSet<PlayerSession>, ticks: u32) {
        let mut sessions = mem::take(&mut self.sessions);
        let mut nearest = mem::take(&mut self.nearest);
        let players = &self.players;
        self.window.begin_ticks(ticks, |session, sent, tick| {
            players
                .get(&session)
                .is_some_and(|player| player.is_answered(sent, tick))
        });
        sessions.extend(
            self.players
                .keys()
                .copied()
                .filter(|session| !blocked.contains(session)),
        );
        sessions.sort_unstable_by_key(|session| session.0);
        self.feeds.sweep();
        for &session in &sessions {
            self.raise_queued(session, &mut nearest);
        }
        self.sessions = sessions;
        self.nearest = nearest;
    }

    pub(crate) fn send(
        &mut self,
        blocked: &FxHashSet<PlayerSession>,
        ticks: u32,
        out: &mut Vec<OutboundPlayerPacket>,
    ) {
        let mut sessions = mem::take(&mut self.sessions);
        let mut nearest = mem::take(&mut self.nearest);
        let mut picks = mem::take(&mut self.picks);
        for &session in sessions.iter().filter(|session| !blocked.contains(session)) {
            self.pick(session, &mut nearest, &mut picks);
        }
        self.send_batches(&picks.near, Limit::Unlimited, out);
        self.release_scenery(Turn::Near, blocked);
        self.release_scenery(Turn::NearMaps, blocked);
        self.send_batches(&picks.late, Limit::Unlimited, out);
        self.send_batches(&picks.far, Limit::Window { ticks }, out);
        self.release_scenery(Turn::Far, blocked);
        self.release_scenery(Turn::FarMaps, blocked);
        self.end_joins(blocked);
        clear_scratch(&mut sessions);
        for lane in [&mut picks.near, &mut picks.late, &mut picks.far] {
            clear_scratch(lane);
        }
        self.sessions = sessions;
        self.nearest = nearest;
        self.picks = picks;
    }

    pub(crate) fn take_requests(&mut self) -> impl Iterator<Item = DimRequests> + '_ {
        self.requests
            .drain()
            .map(|(dim, requests)| DimRequests { dim, requests })
    }

    fn raise_queued(&mut self, session: PlayerSession, nearest: &mut Vec<ColumnPos>) {
        let Some(player) = self.players.get_mut(&session) else {
            return;
        };
        nearest.extend(player.queued.iter().copied());
        keep_nearest(nearest, player.center(), player.raise_budget());
        let dim = player.dim;
        let old_center = player.view_center();
        for column in nearest.iter().copied() {
            take_out(&mut player.queued, column);
            player.wanted.insert(column);
        }
        self.centers
            .replace(session, old_center, player.view_center());
        for column in nearest.drain(..) {
            let at = DimColumn { dim, column };
            self.feeds.open(at);
            self.change_stream(at, |stream| stream.wait(viewer(session)));
        }
    }

    fn pick(&mut self, session: PlayerSession, nearest: &mut Vec<ColumnPos>, picks: &mut Picks) {
        let Some(player) = self.players.get_mut(&session) else {
            return;
        };
        player.pacing.refill();
        let allowed = player.pacing.allowed();
        if allowed == 0 {
            return;
        }
        let dim = player.dim;
        let feeds = &self.feeds;
        nearest.extend(player.wanted.iter().copied().filter(|column| {
            feeds
                .get(DimColumn {
                    dim,
                    column: *column,
                })
                .is_some_and(ChunkStream::is_ready)
        }));
        keep_nearest(nearest, player.center(), allowed);
        let is_late = player.window_wait >= MAX_WAIT_TICKS;
        for column in nearest.drain(..) {
            let picked = if player.is_near(column) {
                &mut picks.near
            } else if is_late {
                &mut picks.late
            } else {
                &mut picks.far
            };
            picked.push(Picked {
                session,
                at: DimColumn { dim, column },
            });
        }
    }

    fn send_batches(
        &mut self,
        picked: &[Picked],
        limit: Limit,
        out: &mut Vec<OutboundPlayerPacket>,
    ) {
        for batch in picked.chunk_by(|left, right| left.session == right.session) {
            let Some(first) = batch.first() else {
                continue;
            };
            let session = first.session;
            let max_bytes = match limit {
                Limit::Unlimited => MAX_BATCH_BYTES,
                Limit::Window { .. } => self.window.room().min(MAX_BATCH_BYTES),
            };
            let mut sends = 0u32;
            let mut batch_bytes = 0usize;
            for picked in batch {
                if batch_bytes >= max_bytes {
                    break;
                }
                let first = sends == 0;
                let handed = self
                    .feeds
                    .hand_over(picked.at, viewer(session), |packet, version| {
                        let column = picked.at.column;
                        let sent_len = packet.unpacked_len().saturating_add(version.logged_bytes());
                        batch_bytes = batch_bytes.saturating_add(sent_len);
                        send_version(session, column, packet, &version.changes, first, out);
                    });
                if !handed {
                    continue;
                }
                if let Some(player) = self.players.get_mut(&session) {
                    take_out(&mut player.wanted, picked.at.column);
                }
                sends = sends.saturating_add(1);
            }
            if sends == 0 {
                if let Limit::Window { ticks } = limit
                    && max_bytes == 0
                    && let Some(player) = self.players.get_mut(&session)
                {
                    player.window_wait = player.window_wait.saturating_add(ticks);
                }
                continue;
            }
            out.push(to(
                session,
                PacketPayload::ChunkBatchFinished(ClientboundChunkBatchFinished {
                    batch_size: VarInt(i32::try_from(sends).unwrap_or(i32::MAX)),
                }),
            ));
            if let Some(player) = self.players.get_mut(&session) {
                if !player.is_near(first.at.column) {
                    player.window_wait = 0;
                }
                let batch = player.pacing.sent_batch(sends);
                self.window.sent(session, Sent::Columns(batch), batch_bytes);
            }
        }
    }
}

fn logged_bytes(change: &ColumnChange) -> usize {
    let heap = match &change.payload {
        PacketPayload::LightUpdate(update) => update.light_data.heap_bytes(),
        PacketPayload::SectionBlocksUpdate(update) => mem::size_of_val(&*update.blocks),
        PacketPayload::BlockEntityData(update) => update
            .data
            .as_ref()
            .map_or(0, |(_, data)| data.heap_bytes()),
        _ => 0,
    };
    mem::size_of::<ColumnChange>().saturating_add(heap)
}

fn send_version(
    session: PlayerSession,
    column: ColumnPos,
    packet: &PackedPacket,
    changes: &[ColumnChange],
    first_of_batch: bool,
    out: &mut Vec<OutboundPlayerPacket>,
) {
    if first_of_batch {
        out.push(to(
            session,
            PacketPayload::ChunkBatchStart(ClientboundChunkBatchStart),
        ));
    }
    out.push(to(
        session,
        PacketPayload::ChunkLoad {
            column,
            packet: packet.clone(),
        },
    ));
    for change in changes {
        out.push(to(session, change.payload.clone()));
    }
}

fn keep_nearest(columns: &mut Vec<ColumnPos>, center: ColumnPos, count: usize) {
    columns.sort_unstable_by_key(|column| column.distance_squared(center));
    columns.truncate(count);
}

fn send_cache_view(
    old: Option<ChunkTrackingView>,
    new: ChunkTrackingView,
    session: PlayerSession,
    out: &mut Vec<OutboundPlayerPacket>,
) {
    let center = old.is_none_or(|old| old.center != new.center).then(|| {
        to(
            session,
            PacketPayload::SetChunkCacheCenter(ClientboundSetChunkCacheCenter {
                x: VarInt(new.center.x),
                z: VarInt(new.center.z),
            }),
        )
    });
    let radius = old.is_none_or(|old| old.distance != new.distance).then(|| {
        to(
            session,
            PacketPayload::SetChunkCacheRadius(ClientboundChunkCacheRadius {
                radius: VarInt(i32::from(new.distance.saturating_sub(VIEW_MARGIN))),
            }),
        )
    });
    let grows = old.is_some_and(|old| old.distance < new.distance);
    let (first, second) = if grows {
        (radius, center)
    } else {
        (center, radius)
    };
    out.extend(first);
    out.extend(second);
}

#[derive(Clone, Debug, Default)]
pub struct DimColumns {
    pub views: Vec<PlayerView>,
    pub versions: Vec<ColumnVersion>,
    pub changes: Vec<ColumnChange>,
    pub positions: Vec<ViewerPosition>,
    pub acks: Vec<BlockActionAck>,
}

impl DimColumns {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.views.is_empty()
            && self.versions.is_empty()
            && self.changes.is_empty()
            && self.positions.is_empty()
            && self.acks.is_empty()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::borrow::Cow;
    use std::hash::BuildHasher;

    use super::*;
    use crate::column_packing::PackJob;
    use bevy_ecs::world::World as EcsWorld;
    use mcrs_minecraft_protocol::{CompressionThreshold, PacketEncoder};
    use mcrs_minecraft_protocol_clientbound::chunk::ChunkBlockUpdateEntry;
    use mcrs_minecraft_protocol_clientbound::clientbound::{
        ClientboundBlockEvent, ClientboundBlockUpdate, ClientboundLevelEvent,
        ClientboundSectionBlocksUpdate,
    };
    use mcrs_voxel::{BlockPos, SectionPos};
    use rustc_hash::FxBuildHasher;

    fn dim() -> Entity {
        EcsWorld::new().spawn_empty().id()
    }

    fn view_at(x: i32) -> ChunkTrackingView {
        ChunkTrackingView::new(ColumnPos::new(x, 0), 1, 1)
    }

    fn report(
        views: &mut ColumnViews,
        dim: Entity,
        reported: Vec<PlayerView>,
    ) -> Vec<OutboundPlayerPacket> {
        let mut out = Vec::new();
        views.take_dim(
            dim,
            DimColumns {
                views: reported,
                ..DimColumns::default()
            },
            &mut out,
        );
        out
    }

    fn look(
        views: &mut ColumnViews,
        dim: Entity,
        session: PlayerSession,
        x: i32,
    ) -> Vec<OutboundPlayerPacket> {
        let view = Some(view_at(x));
        report(views, dim, vec![PlayerView { session, view }])
    }

    fn stand(views: &mut ColumnViews, dim: Entity, session: PlayerSession, position: DVec3) {
        let mut views_out = Vec::new();
        views.take_dim(
            dim,
            DimColumns {
                positions: vec![ViewerPosition { session, position }],
                ..DimColumns::default()
            },
            &mut views_out,
        );
    }

    fn subscription(views: &ColumnViews, dim: Entity, column: ColumnPos) -> SubscriptionId {
        views.feeds.subscription(DimColumn { dim, column }).unwrap()
    }

    fn wanted(requests: &[ColumnRequest]) -> Vec<ColumnPos> {
        requests
            .iter()
            .filter_map(|request| match request {
                ColumnRequest::Want { column, .. } => Some(*column),
                ColumnRequest::Drop(_) => None,
            })
            .collect()
    }

    const COMPRESSED: CompressionThreshold = CompressionThreshold(0);

    pub(crate) fn packed(packet: &[u8], threshold: CompressionThreshold) -> PackedPacket {
        PackedPacket::pack(packet, threshold, &mut PacketEncoder::default())
            .expect("the packet packs")
    }

    pub(crate) fn version(
        column: ColumnPos,
        subscription: SubscriptionId,
        packet: &'static [u8],
    ) -> ColumnVersion {
        ColumnVersion {
            column,
            subscription,
            packet: Bytes::from_static(packet),
        }
    }

    fn publish(views: &mut ColumnViews, dim: Entity, column: ColumnPos, packet: &'static [u8]) {
        let version = version(column, subscription(views, dim, column), packet);
        land(views, dim, version);
    }

    fn send_to_unblocked(
        views: &mut ColumnViews,
        blocked: &FxHashSet<PlayerSession>,
    ) -> Vec<OutboundPlayerPacket> {
        let mut out = Vec::new();
        views.begin_ticks(blocked, 1);
        views.send(blocked, 1, &mut out);
        out
    }

    fn land(views: &mut ColumnViews, dim: Entity, version: ColumnVersion) {
        let mut unpacked = UnpackedColumns::default();
        views.take_version(dim, version, &mut unpacked);
        let UnpackedColumns {
            publications,
            packets,
        } = unpacked;
        let job = PackJob::new(packets, COMPRESSED);
        views.take_packed(publications, job.run().0);
    }

    fn block_change(column: ColumnPos) -> ColumnChange {
        ColumnChange {
            column,
            payload: PacketPayload::BlockUpdate(ClientboundBlockUpdate {
                block_pos: BlockPos::new(column.x * 16, 0, column.z * 16),
                block_state_id: mcrs_minecraft_wire::BlockStateNumber(1),
            }),
            audience: ColumnAudience::Everyone,
        }
    }

    fn send(views: &mut ColumnViews) -> Vec<OutboundPlayerPacket> {
        send_to_unblocked(views, &FxHashSet::default())
    }

    fn wants(views: &ColumnViews, dim: Entity) -> Vec<ColumnRequest> {
        views.requests.get(&dim).cloned().unwrap_or_default()
    }

    #[test]
    fn a_change_published_with_a_version_reaches_a_waiting_client_after_the_column() {
        let dim = dim();
        let session = PlayerSession(1);
        let column = ColumnPos::new(0, 0);
        let mut views = ColumnViews::default();
        look(&mut views, dim, session, 0);
        send(&mut views);

        publish(&mut views, dim, column, b"column");
        let mut out = Vec::new();
        views.take_change(dim, block_change(column));
        views.take_changes(&mut out);
        assert!(out.is_empty(), "nobody holds the column yet");

        let sent: Vec<&str> = send(&mut views)
            .iter()
            .map(|packet| match &packet.data {
                PacketPayload::ChunkBatchStart(_) => "start",
                PacketPayload::ChunkLoad { .. } => "load",
                PacketPayload::BlockUpdate(_) => "change",
                PacketPayload::ChunkBatchFinished(_) => "finish",
                _ => "other",
            })
            .collect();
        assert_eq!(sent, ["start", "load", "change", "finish"]);

        views.take_change(dim, block_change(column));
        views.take_changes(&mut out);
        assert!(
            matches!(&out[..], [packet] if matches!(&packet.target, PacketTarget::PlayerSet(set) if set.as_slice() == [session])),
            "a change after the send goes to the holder: {out:?}"
        );
    }

    #[test]
    fn a_failed_pack_asks_again_only_after_a_change_of_the_column() {
        let dim = dim();
        let column = ColumnPos::new(0, 0);
        let mut views = ColumnViews::default();
        look(&mut views, dim, PlayerSession(1), 0);
        send(&mut views);
        views.requests.clear();

        publish(&mut views, dim, column, b"");
        look(&mut views, dim, PlayerSession(2), 0);
        assert_eq!(loaded(&send(&mut views)), []);
        assert_eq!(wants(&views, dim), []);

        views.take_change(dim, block_change(column));
        assert_eq!(wanted(&wants(&views, dim)), [column]);
        publish(&mut views, dim, column, b"column");
        assert_eq!(
            loaded(&send(&mut views)),
            [packed(b"column", COMPRESSED), packed(b"column", COMPRESSED)]
        );
    }

    #[test]
    fn a_change_for_newcomers_reaches_only_the_clients_that_take_the_column_later() {
        let dim = dim();
        let (holder, newcomer) = (PlayerSession(1), PlayerSession(2));
        let column = ColumnPos::new(0, 0);
        let mut views = ColumnViews::default();
        look(&mut views, dim, holder, 0);
        send(&mut views);
        publish(&mut views, dim, column, b"column");
        send(&mut views);

        let mut out = Vec::new();
        let silent = ColumnChange {
            audience: ColumnAudience::Newcomers,
            ..block_change(column)
        };
        views.take_change(dim, silent);
        views.take_changes(&mut out);
        assert!(out.is_empty(), "the holder hears nothing: {out:?}");

        look(&mut views, dim, newcomer, 0);
        let updates = send(&mut views)
            .iter()
            .filter(|packet| matches!(packet.data, PacketPayload::BlockUpdate(_)))
            .count();
        assert_eq!(updates, 1);
    }

    #[test]
    fn a_change_reaches_exactly_the_holders_among_views_on_all_sides() {
        let mut views = ColumnViews::default();
        let dim = dim();
        let changed = ColumnPos::new(0, 0);
        let sides: Vec<ChunkTrackingView> = (-3..=3)
            .flat_map(|x| (-3..=3).map(move |z| ColumnPos::new(x, z)))
            .zip([1, 2].into_iter().cycle())
            .map(|(center, distance)| ChunkTrackingView::new(center, distance, 1))
            .collect();
        let players = || (0..).map(PlayerSession).zip(&sides);
        let reported = players().map(|(session, &view)| PlayerView {
            session,
            view: Some(view),
        });
        report(&mut views, dim, reported.collect());
        send(&mut views);
        publish(&mut views, dim, changed, b"column");
        send(&mut views);

        let mut holders: Vec<PlayerSession> = players()
            .filter(|(_, view)| view.reaches(changed, 0))
            .map(|(session, _)| session)
            .collect();
        let near = ChunkTrackingView::new(changed, 1, 1);
        let far = ChunkTrackingView::new(ColumnPos::new(9, 9), 1, 1);
        let closes = holders.remove(0);
        let leaves = holders.remove(0);
        let stays = holders[0];
        let [waits, queues] = [100, 101].map(PlayerSession);
        let see = |session, view| PlayerView { session, view };
        report(&mut views, dim, vec![see(waits, Some(near))]);
        views.begin_ticks(&FxHashSet::default(), 1);
        let moves = vec![
            see(queues, Some(near)),
            see(closes, None),
            see(leaves, Some(far)),
            see(stays, Some(near)),
        ];
        report(&mut views, dim, moves);

        views.take_change(dim, block_change(changed));
        let mut out = Vec::new();
        views.take_changes(&mut out);

        let held = (0..=queues.0)
            .filter(|&session| views.holds(PlayerSession(session), changed))
            .count();
        let stream = views.feeds.get(DimColumn {
            dim,
            column: changed,
        });
        assert_eq!(stream.map(ChunkStream::holders), Some(held));
        let targets: Vec<&PacketTarget> = out.iter().map(|packet| &packet.target).collect();
        assert_eq!(targets, [&PacketTarget::PlayerSet(holders.into())]);
    }

    #[test]
    fn a_block_event_reaches_only_the_clients_that_hold_the_column_when_it_happens() {
        let dim = dim();
        let session = PlayerSession(1);
        let column = ColumnPos::new(0, 0);
        let mut views = ColumnViews::default();
        look(&mut views, dim, session, 0);
        send(&mut views);
        let event = ColumnChange {
            column,
            payload: PacketPayload::BlockEvent(ClientboundBlockEvent {
                pos: BlockPos::new(0, 0, 0),
                action: 1,
                param: 0,
                block: VarInt(1),
            }),
            audience: ColumnAudience::Holders {
                except: None,
                near: Some(BlockPos::new(0, 0, 0)),
            },
        };

        publish(&mut views, dim, column, b"column");
        let mut out = Vec::new();
        views.take_change(dim, event.clone());
        views.take_changes(&mut out);
        assert!(out.is_empty(), "nobody holds the column yet");
        let sent = send(&mut views);
        assert!(
            !sent
                .iter()
                .any(|packet| matches!(packet.data, PacketPayload::BlockEvent(_))),
            "the event does not follow the column to a client that waited for it: {sent:?}"
        );

        stand(&mut views, dim, session, DVec3::new(0.0, 63.99, 0.0));
        views.take_change(dim, event);
        views.take_changes(&mut out);
        assert!(
            matches!(&out[..], [packet] if matches!(packet.data, PacketPayload::BlockEvent(_))),
            "an event after the send goes to the holder: {out:?}"
        );
    }

    #[test]
    fn a_block_event_reaches_a_holder_strictly_within_64_blocks_of_the_block_corner() {
        let dim = dim();
        let session = PlayerSession(1);
        let column = ColumnPos::new(0, 0);
        let mut views = ColumnViews::default();
        look(&mut views, dim, session, 0);
        send(&mut views);
        publish(&mut views, dim, column, b"column");
        send(&mut views);
        let event = ColumnChange {
            column,
            payload: PacketPayload::BlockEvent(ClientboundBlockEvent {
                pos: BlockPos::new(2, 10, 3),
                action: 1,
                param: 0,
                block: VarInt(1),
            }),
            audience: ColumnAudience::Holders {
                except: None,
                near: Some(BlockPos::new(2, 10, 3)),
            },
        };
        let mut heard = Vec::new();
        for y in [74.0, 73.99] {
            stand(&mut views, dim, session, DVec3::new(2.0, y, 3.0));
            let mut out = Vec::new();
            views.take_change(dim, event.clone());
            views.take_changes(&mut out);
            heard.push(out.len());
        }
        assert_eq!(
            heard,
            [0, 1],
            "SIM-BEV-004: 64.0 is out of range, 63.99 is in"
        );
    }

    #[test]
    fn an_event_skips_the_client_that_caused_it_and_the_acks_follow_the_changes() {
        let dim = dim();
        let (breaker, watcher) = (PlayerSession(1), PlayerSession(2));
        let column = ColumnPos::new(0, 0);
        let mut views = ColumnViews::default();
        for session in [breaker, watcher] {
            look(&mut views, dim, session, 0);
        }
        send(&mut views);
        publish(&mut views, dim, column, b"column");
        send(&mut views);
        let event = ColumnChange {
            column,
            payload: PacketPayload::LevelEvent(ClientboundLevelEvent {
                effect: 2001,
                pos: BlockPos::new(0, 0, 0),
                effect_data: 1,
                global: false,
            }),
            audience: ColumnAudience::Holders {
                except: Some(breaker),
                near: None,
            },
        };

        let mut views_out = Vec::new();
        let mut out = Vec::new();
        views.take_dim(
            dim,
            DimColumns {
                changes: vec![event, block_change(column)],
                acks: vec![BlockActionAck {
                    session: breaker,
                    sequence: 5,
                }],
                ..DimColumns::default()
            },
            &mut views_out,
        );
        views.take_changes(&mut out);

        let sent: Vec<(&str, Vec<PlayerSession>)> = out
            .iter()
            .map(|packet| {
                let to = match &packet.target {
                    PacketTarget::PlayerSet(set) => set.to_vec(),
                    PacketTarget::SinglePlayer(session) => vec![*session],
                    _ => Vec::new(),
                };
                let kind = match packet.data {
                    PacketPayload::LevelEvent(_) => "event",
                    PacketPayload::BlockUpdate(_) => "change",
                    PacketPayload::BlockChangedAck(_) => "ack",
                    _ => "other",
                };
                (kind, to)
            })
            .collect();
        assert_eq!(
            sent,
            [
                ("event", vec![watcher]),
                ("change", vec![breaker, watcher]),
                ("ack", vec![breaker]),
            ]
        );
    }

    #[test]
    fn clients_of_one_column_share_one_version_and_get_it_nearest_first() {
        let dim = dim();
        let near = ColumnPos::new(0, 0);
        let far = ColumnPos::new(1, 1);
        let mut views = ColumnViews::default();
        for session in [PlayerSession(1), PlayerSession(2)] {
            look(&mut views, dim, session, 0);
        }
        send(&mut views);
        let asked = wanted(&wants(&views, dim));
        assert_eq!(
            asked.iter().filter(|column| **column == near).count(),
            1,
            "one version is asked for all clients"
        );

        publish(&mut views, dim, far, b"far");
        publish(&mut views, dim, near, b"near");
        let loads: Vec<(PlayerSession, ColumnPos, PackedPacket)> = send(&mut views)
            .into_iter()
            .filter_map(|packet| match (packet.target, packet.data) {
                (
                    PacketTarget::SinglePlayer(session),
                    PacketPayload::ChunkLoad { column, packet, .. },
                ) => Some((session, column, packet)),
                _ => None,
            })
            .collect();
        let order: Vec<(PlayerSession, ColumnPos)> = loads
            .iter()
            .map(|(session, column, _)| (*session, *column))
            .collect();
        assert_eq!(
            order,
            [
                (PlayerSession(1), near),
                (PlayerSession(1), far),
                (PlayerSession(2), near),
                (PlayerSession(2), far),
            ]
        );
        assert_eq!(
            loads[0].2.bytes().as_ptr(),
            loads[2].2.bytes().as_ptr(),
            "both clients get the same bytes of the column"
        );
    }

    fn loaded(packets: &[OutboundPlayerPacket]) -> Vec<PackedPacket> {
        packets
            .iter()
            .filter_map(|packet| match &packet.data {
                PacketPayload::ChunkLoad { packet, .. } => Some(packet.clone()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn later_clients_get_a_version_until_it_is_600_ticks_old() {
        let dim = dim();
        let column = ColumnPos::new(0, 0);
        let mut views = ColumnViews::default();
        look(&mut views, dim, PlayerSession(0), 0);
        send(&mut views);
        publish(&mut views, dim, column, b"column");
        let first = loaded(&send(&mut views));
        views.requests.clear();
        let pointers = |loads: &[PackedPacket]| {
            loads
                .iter()
                .map(|load| load.bytes().as_ptr())
                .collect::<Vec<_>>()
        };

        for age in 2..=VERSION_LIFE_TICKS {
            let session = PlayerSession(age as u32);
            look(&mut views, dim, session, 0);
            let later = loaded(&send(&mut views));

            let kept = age < VERSION_LIFE_TICKS;
            let expected = if kept { pointers(&first) } else { Vec::new() };
            assert_eq!(pointers(&later), expected, "{age}");
            assert_eq!(
                wanted(&wants(&views, dim)).contains(&column),
                !kept,
                "{age}"
            );
        }
    }

    #[test]
    fn an_old_version_stays_for_a_waiting_client_and_goes_after_it_took_it() {
        let dim = dim();
        let session = PlayerSession(1);
        let column = ColumnPos::new(0, 0);
        let mut views = ColumnViews::default();
        look(&mut views, dim, session, 0);
        send(&mut views);
        publish(&mut views, dim, column, b"column");
        let blocked: FxHashSet<PlayerSession> = [session].into_iter().collect();
        for _ in 0..VERSION_LIFE_TICKS {
            send_to_unblocked(&mut views, &blocked);
        }

        assert_eq!(loaded(&send(&mut views)).len(), 1);
        send(&mut views);
        assert!(
            views
                .feeds
                .get(DimColumn { dim, column })
                .is_some_and(|stream| !stream.is_ready())
        );
    }

    #[test]
    fn the_byte_limit_evicts_the_oldest_kept_version_and_no_waited_one() {
        let dim = dim();
        let (taker, waiter) = (PlayerSession(1), PlayerSession(2));
        let waited = ColumnPos::new(10, 0);
        let (old, young) = (ColumnPos::new(0, 0), ColumnPos::new(1, 0));
        let mut views = ColumnViews::default();
        look(&mut views, dim, taker, 0);
        look(&mut views, dim, waiter, 10);
        let blocked: FxHashSet<PlayerSession> = [waiter].into_iter().collect();
        send(&mut views);
        views.requests.clear();
        let ids = [waited, old, young].map(|column| (column, subscription(&views, dim, column)));
        let version = |wanted| {
            let (_, id) = ids.iter().find(|(column, _)| *column == wanted).unwrap();
            version(wanted, *id, b"column")
        };
        let blocks =
            vec![ChunkBlockUpdateEntry::new(); MAX_VERSION_BYTES * 3 / 8 / size_of::<u64>()];
        let large_change = |column: ColumnPos| ColumnChange {
            column,
            payload: PacketPayload::SectionBlocksUpdate(ClientboundSectionBlocksUpdate {
                chunk_pos: SectionPos::new(column.x, 0, column.z),
                blocks: Cow::Owned(blocks.clone()),
            }),
            audience: ColumnAudience::Everyone,
        };

        land(&mut views, dim, version(waited));
        views.take_change(dim, large_change(waited));
        for column in [old, young] {
            land(&mut views, dim, version(column));
            views.take_change(dim, large_change(column));
            send_to_unblocked(&mut views, &blocked);
            views.acknowledge_batch(taker, 9.0);
        }
        send_to_unblocked(&mut views, &blocked);

        let ready = [waited, old, young].map(|column| {
            views
                .feeds
                .get(DimColumn { dim, column })
                .is_some_and(ChunkStream::is_ready)
        });
        assert_eq!(ready, [true, false, true]);
        assert!(
            wants(&views, dim).is_empty(),
            "an eviction asks for nothing"
        );
    }

    #[test]
    fn a_version_of_a_dropped_subscription_does_not_answer_the_next_one() {
        let dim = dim();
        let session = PlayerSession(1);
        let column = ColumnPos::new(-1, 0);
        let mut views = ColumnViews::default();
        look(&mut views, dim, session, 0);
        send(&mut views);
        let late = version(column, subscription(&views, dim, column), b"old");
        look(&mut views, dim, session, 1);
        look(&mut views, dim, session, 0);
        send(&mut views);

        land(&mut views, dim, late);
        publish(&mut views, dim, column, b"new");

        assert_eq!(
            loaded(&send(&mut views)),
            [packed(b"new", COMPRESSED)],
            "the version from before the drop misses the changes of the gap"
        );
    }

    #[test]
    fn a_column_that_leaves_the_view_is_forgotten_and_its_stream_dropped() {
        let dim = dim();
        let session = PlayerSession(1);
        let column = ColumnPos::new(-1, 0);
        let mut views = ColumnViews::default();
        look(&mut views, dim, session, 0);
        send(&mut views);
        publish(&mut views, dim, column, b"column");
        send(&mut views);
        assert!(views.holds(session, column));
        views.requests.clear();

        let out = look(&mut views, dim, session, 1);

        assert!(out.iter().any(|packet| matches!(
            packet.data,
            PacketPayload::ChunkUnload(ClientboundForgetLevelChunk { x: -1, z: 0 })
        )));
        assert!(wants(&views, dim).contains(&ColumnRequest::Drop(column)));
        assert!(!views.holds(session, column));
    }

    #[test]
    fn a_view_that_grows_sends_its_radius_before_its_centre() {
        #[derive(Debug, PartialEq)]
        enum Sent {
            Center(i32),
            Radius(i32),
        }

        let view = |x, distance| ChunkTrackingView::new(ColumnPos::new(x, 0), distance, 1);
        let cases = [
            (
                "a move that grows",
                Some(view(0, 3)),
                view(5, 8),
                [Sent::Radius(7), Sent::Center(5)],
            ),
            (
                "a move that shrinks",
                Some(view(0, 8)),
                view(5, 3),
                [Sent::Center(5), Sent::Radius(2)],
            ),
            (
                "a first view",
                None,
                view(5, 8),
                [Sent::Center(5), Sent::Radius(7)],
            ),
        ];
        for (name, old, new, expected) in cases {
            let dim = dim();
            let session = PlayerSession(1);
            let mut views = ColumnViews::default();
            let mut enter = |view| {
                let view = Some(view);
                report(&mut views, dim, vec![PlayerView { session, view }])
            };
            if let Some(old) = old {
                enter(old);
            }
            let sent: Vec<_> = enter(new)
                .into_iter()
                .filter_map(|packet| match packet.data {
                    PacketPayload::SetChunkCacheCenter(center) => Some(Sent::Center(center.x.0)),
                    PacketPayload::SetChunkCacheRadius(radius) => {
                        Some(Sent::Radius(radius.radius.0))
                    }
                    _ => None,
                })
                .collect();
            assert_eq!(sent, expected, "{name}");
        }
    }

    #[test]
    fn a_view_that_moves_to_another_dimension_lets_go_of_the_old_streams() {
        let mut world = EcsWorld::new();
        let (old, new) = (world.spawn_empty().id(), world.spawn_empty().id());
        let session = PlayerSession(1);
        let column = ColumnPos::new(0, 0);
        let mut views = ColumnViews::default();
        look(&mut views, old, session, 0);
        send(&mut views);
        publish(&mut views, old, column, b"column");
        send(&mut views);
        views.requests.clear();

        look(&mut views, new, session, 0);
        send(&mut views);

        assert!(wants(&views, old).contains(&ColumnRequest::Drop(column)));
        assert!(wanted(&wants(&views, new)).contains(&column));
        assert!(
            !views.holds(session, column),
            "the respawn drops what the client held"
        );
    }

    #[test]
    fn the_near_columns_of_a_new_player_go_before_the_late_columns_of_an_old_player() {
        let dim = dim();
        let (old, new) = (PlayerSession(1), PlayerSession(2));
        let (far, near) = (ColumnPos::new(3, 0), ColumnPos::new(100, 0));
        let mut views = ColumnViews::default();
        let join = |views: &mut ColumnViews, session, x| {
            let view = Some(ChunkTrackingView::new(ColumnPos::new(x, 0), 4, 1));
            report(views, dim, vec![PlayerView { session, view }]);
        };
        let send_columns = |views: &mut ColumnViews| -> Vec<(PacketTarget, ColumnPos)> {
            views.window.sent(old, Sent::Scenery, usize::MAX);
            let sent = send(views).into_iter();
            sent.filter_map(|packet| match packet.data {
                PacketPayload::ChunkLoad { column, .. } => Some((packet.target, column)),
                _ => None,
            })
            .collect()
        };
        join(&mut views, old, 0);
        while views.feeds.get(DimColumn { dim, column: far }).is_none() {
            send_columns(&mut views);
        }
        publish(&mut views, dim, far, b"column");
        for _ in 1..MAX_WAIT_TICKS {
            assert_eq!(send_columns(&mut views), [], "the window has no room");
        }
        join(&mut views, new, 100);
        assert_eq!(send_columns(&mut views), [], "the window has no room");
        publish(&mut views, dim, near, b"column");
        assert_eq!(
            send_columns(&mut views),
            [
                (PacketTarget::SinglePlayer(new), near),
                (PacketTarget::SinglePlayer(old), far),
            ]
        );
    }

    fn sorted_requests(views: &mut ColumnViews) -> Vec<String> {
        let mut requests: Vec<String> = views
            .take_requests()
            .flat_map(|DimRequests { dim, requests }| {
                requests
                    .into_iter()
                    .map(move |request| format!("{dim} {request:?}"))
            })
            .collect();
        requests.sort_unstable();
        requests
    }

    #[test]
    fn views_that_arrive_together_act_as_views_that_arrive_one_by_one() {
        let mut world = EcsWorld::new();
        let dims = [world.spawn_empty().id(), world.spawn_empty().id()];
        let roll = |tick: u64, session: u32, salt: u64| {
            FxBuildHasher.hash_one((tick, u64::from(session), salt)) >> 32
        };
        let mut together = ColumnViews::default();
        let mut one_by_one = ColumnViews::default();
        let mut dropped = 0;
        for tick in 0..300 {
            let dim = dims[usize::from(roll(tick, 0, 0) % 4 == 0)];
            let everyone_leaves = tick % 40 == 39;
            let reported: Vec<PlayerView> = (0..12)
                .filter(|&session| everyone_leaves || roll(tick, session, 1) % 3 == 0)
                .map(|session| PlayerView {
                    session: PlayerSession(session),
                    view: (!everyone_leaves && roll(tick, session, 2) % 3 != 0)
                        .then(|| view_at((roll(tick, session, 3) % 4) as i32)),
                })
                .collect();
            let batched = report(&mut together, dim, reported.clone());
            let single: Vec<OutboundPlayerPacket> = reported
                .into_iter()
                .flat_map(|view| report(&mut one_by_one, dim, vec![view]))
                .collect();
            assert_eq!(format!("{batched:?}"), format!("{single:?}"), "tick {tick}");
            let requests = sorted_requests(&mut together);
            assert_eq!(requests, sorted_requests(&mut one_by_one), "tick {tick}");
            dropped += requests.len();

            for views in [&mut together, &mut one_by_one] {
                send(views);
                for x in -3..8 {
                    let column = ColumnPos::new(x, 0);
                    if views.feeds.get(DimColumn { dim, column }).is_some() {
                        publish(views, dim, column, b"column");
                    }
                }
            }
            assert_eq!(
                format!("{:?}", send(&mut together)),
                format!("{:?}", send(&mut one_by_one)),
                "tick {tick}"
            );
        }
        assert!(dropped > 0, "the views drop columns");
    }
}
