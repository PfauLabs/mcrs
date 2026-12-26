use std::collections::hash_map::Entry;
use std::collections::{BTreeMap, VecDeque};
use std::mem;

use bevy_ecs::entity::Entity;
use bevy_math::DVec3;
use bytes::Bytes;
use mcrs_engine_muxer::{ChunkStream, StreamNeed, StreamVersion};
use mcrs_engine_tile_delta::ViewerId;
use mcrs_minecraft_engine_column_lifecycle::MAX_SPAWNS_PER_TICK;
use mcrs_minecraft_engine_session::{ChunkTrackingView, PlayerSession, VIEW_MARGIN};
use mcrs_minecraft_numeric::{Itself, OnEqual, SortedVec};
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol::frame::PacketLife;
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundBlockChangedAck, ClientboundChunkBatchFinished, ClientboundChunkBatchStart,
    ClientboundChunkCacheRadius, ClientboundForgetLevelChunk, ClientboundPing,
    ClientboundSetChunkCacheCenter,
};
use mcrs_voxel::ColumnPos;
use rustc_hash::{FxHashMap, FxHashSet};
use smallvec::SmallVec;

use crate::batch_pacing::BatchPacing;
use crate::edge_ping::{EdgePing, ping_tick};
use crate::edge_stats::EdgeStats;
use crate::slots::{Sent, Slots, Turn, is_since};
use mcrs_minecraft_engine_bridge::{ReleasedPart, SceneryPlace, SceneryRelease, SceneryReport};
use mcrs_minecraft_engine_bus::{
    BlockActionAck, ColumnChange, ColumnRequest, ColumnVersion, OutboundPlayerPacket,
    PacketPayload, PacketTarget, PlayerView, SubscriptionId, ViewerPosition, to,
};

const NEAR_COLUMNS: u32 = 2;

const MAX_WAIT_TICKS: u32 = 100;

const MAX_BATCH_BYTES: usize = 4 * mcrs_minecraft_network::MAX_QUEUED_BYTES_PER_SOCKET;

const VERSION_LIFE_TICKS: u64 = 600;

const MAX_VERSION_BYTES: usize = 64 * 1024 * 1024;

#[derive(Default)]
pub struct ColumnViews {
    players: FxHashMap<PlayerSession, PlayerColumns>,
    feeds: Feeds,
    requests: FxHashMap<Entity, Vec<ColumnRequest>>,
    sessions: Vec<PlayerSession>,
    nearest: Vec<ColumnPos>,
    picks: Picks,
    slots: Slots,
    probe_answers: Vec<ProbeAnswer>,
    joins: BTreeMap<u32, Join>,
    releases: Vec<SceneryRelease>,
    closed: SortedVec<ViewerId, Itself>,
    left: FxHashSet<DimColumn>,
    changes: Vec<DimChange>,
    acks: Vec<BlockActionAck>,
}

struct ProbeAnswer {
    session: PlayerSession,
    tick: u32,
}

struct Join {
    number: u32,
    since: u32,
    held: Vec<SceneryPlace>,
    near_released: Option<u32>,
    is_probed: bool,
    awaits_ping: bool,
}

impl Join {
    fn new(number: u32, since: u32) -> Self {
        Self {
            number,
            since,
            held: Vec::new(),
            near_released: None,
            is_probed: false,
            awaits_ping: false,
        }
    }

    fn hold(&mut self, place: SceneryPlace) {
        if !self.held.contains(&place) {
            self.held.push(place);
        }
    }

    fn holds_near(&self, player: &PlayerColumns) -> bool {
        self.held.iter().any(|&place| player.is_near_place(place))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SceneryStep {
    Near,
    NearMaps,
    Far,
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
    stream: ChunkStream<ColumnChange>,
    subscription: SubscriptionId,
    publication: u64,
}

#[derive(Clone, Copy)]
struct Publication {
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
    fn get(&self, at: DimColumn) -> Option<&ChunkStream<ColumnChange>> {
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
        change: impl FnOnce(&mut ChunkStream<ColumnChange>) -> R,
    ) -> Option<R> {
        let feed = self.streams.get_mut(&at)?;
        let before = feed.stream.version_len();
        let result = change(&mut feed.stream);
        self.bytes = self
            .bytes
            .saturating_sub(before)
            .saturating_add(feed.stream.version_len());
        Some(result)
    }

    fn publish(&mut self, at: DimColumn, subscription: SubscriptionId, bytes: Bytes) {
        let Some(feed) = self
            .streams
            .get_mut(&at)
            .filter(|feed| feed.subscription == subscription)
        else {
            return;
        };
        if feed.stream.is_waited() {
            self.serial = self.serial.wrapping_add(1);
            feed.publication = self.serial;
            self.ages.push_back(Publication {
                at,
                serial: self.serial,
                tick: self.now,
            });
        }
        self.update(at, |stream| stream.publish(bytes));
    }

    fn hand_over(
        &mut self,
        at: DimColumn,
        viewer: ViewerId,
        send: impl FnOnce(&StreamVersion<ColumnChange>),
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
            let published = self.is_published(at, serial);
            if published && self.get(at).is_some_and(ChunkStream::is_waited) {
                waited = waited.saturating_add(1);
                continue;
            }
            self.ages.remove(waited);
            if published {
                self.update(at, ChunkStream::evict);
            }
        }
    }

    fn is_published(&self, at: DimColumn, serial: u64) -> bool {
        self.streams
            .get(&at)
            .is_some_and(|feed| feed.publication == serial)
    }
}

struct PlayerColumns {
    dim: Entity,
    view: ChunkTrackingView,
    position: Option<DVec3>,
    queued: FxHashSet<ColumnPos>,
    wanted: FxHashSet<ColumnPos>,
    pacing: BatchPacing,
    fastest_answer: Option<u32>,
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
            fastest_answer: None,
            answered_scenery: None,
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

    fn is_answered(&self, sent: Sent) -> bool {
        match sent {
            Sent::Columns(batch) => self.pacing.is_answered(batch),
            Sent::Scenery(tick) => self
                .answered_scenery
                .is_some_and(|answered| is_since(answered, tick)),
        }
    }

    fn are_near_columns_sent(&self) -> bool {
        let mut waiting = self.queued.iter().chain(&self.wanted);
        !waiting.any(|&column| self.is_near(column))
    }

    fn is_near_place(&self, place: SceneryPlace) -> bool {
        match place {
            SceneryPlace::Column(column) | SceneryPlace::Map(Some(column)) => {
                self.view.reaches(column, 0) && self.is_near(column)
            }
            SceneryPlace::Map(None) => true,
            SceneryPlace::AfterView => false,
        }
    }

    fn scenery_step(&self, place: SceneryPlace) -> Option<SceneryStep> {
        let is_near = self.is_near_place(place);
        let is_sent = match place {
            SceneryPlace::Column(column) | SceneryPlace::Map(Some(column)) => {
                matches!(self.state(column), Some(ColumnState::Sent) | None)
            }
            SceneryPlace::Map(None) => self.are_near_columns_sent(),
            SceneryPlace::AfterView => false,
        };
        let step = match place {
            SceneryPlace::Column(_) if is_near => SceneryStep::Near,
            SceneryPlace::Column(_) => SceneryStep::Far,
            SceneryPlace::Map(_) if is_near => SceneryStep::NearMaps,
            SceneryPlace::Map(_) | SceneryPlace::AfterView => return None,
        };
        is_sent.then_some(step)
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

struct Picked {
    session: PlayerSession,
    at: DimColumn,
}

impl Picked {
    fn is_same_player(&self, other: &Self) -> bool {
        self.session == other.session
    }
}

#[derive(Default)]
struct Picks {
    near: Vec<Picked>,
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

    pub fn acknowledge_batch(&mut self, session: PlayerSession, desired_columns_per_tick: f32) {
        if let Some(player) = self.players.get_mut(&session) {
            player.pacing.acknowledge(desired_columns_per_tick);
        }
    }

    pub(crate) fn acknowledge_ping(&mut self, session: PlayerSession, ping: i32) {
        let tick = ping_tick(ping, self.slots.now());
        match EdgePing::of(ping) {
            Some(EdgePing::Scenery) => {
                if let Some(player) = self.players.get_mut(&session) {
                    player.answered_scenery = Some(tick);
                }
            }
            Some(EdgePing::Probe) => self.probe_answers.push(ProbeAnswer { session, tick }),
            None => {}
        }
    }

    pub(crate) fn take_report(&mut self, session: PlayerSession, report: SceneryReport) {
        match report {
            SceneryReport::Joined { join } => {
                let join = Join::new(join, self.slots.now());
                self.joins.insert(session.0, join);
                if let Some(player) = self.players.get_mut(&session) {
                    player.fastest_answer = None;
                }
            }
            SceneryReport::Held { place } => {
                if let Some(join) = self.joins.get_mut(&session.0) {
                    join.hold(place);
                }
            }
        }
    }

    fn begin_ticks(&mut self, ticks: u32) {
        self.slots.begin_ticks(ticks);
        let now = self.slots.now();
        for ProbeAnswer { session, tick } in self.probe_answers.drain(..) {
            let Some(player) = self.players.get_mut(&session) else {
                continue;
            };
            let age = now.wrapping_sub(tick);
            let fastest = player
                .fastest_answer
                .map_or(age, |fastest| fastest.min(age));
            player.fastest_answer = Some(fastest);
            self.slots.answer_probe(session, tick, fastest);
        }
        let players = &self.players;
        let joins = &self.joins;
        self.slots.settle(
            |session, sent| {
                players
                    .get(&session)
                    .is_some_and(|player| player.is_answered(sent))
            },
            |session| {
                let player = players.get(&session);
                let join = joins.get(&session.0);
                player
                    .zip(join)
                    .is_some_and(|(player, join)| !player.is_view_sent() || join.holds_near(player))
            },
            |session| {
                players
                    .get(&session)
                    .and_then(|player| player.fastest_answer)
            },
        );
    }

    fn release_scenery(
        &mut self,
        step: SceneryStep,
        blocked: &FxHashSet<PlayerSession>,
        out: &mut Vec<OutboundPlayerPacket>,
    ) {
        let now = self.slots.now();
        for (&session, join) in &mut self.joins {
            let session = PlayerSession(session);
            let Some(player) = self.players.get(&session) else {
                continue;
            };
            let is_ready = |place: &SceneryPlace| player.scenery_step(*place) == Some(step);
            if blocked.contains(&session) || !join.held.iter().any(is_ready) {
                continue;
            }
            if step == SceneryStep::NearMaps {
                match self.slots.take(session) {
                    Turn::Held => {}
                    Turn::Taken => out.push(probe(session, now)),
                    Turn::Refused => {
                        join.since = now;
                        continue;
                    }
                }
            }
            let number = join.number;
            self.releases.extend(
                join.held
                    .extract_if(.., |place| is_ready(place))
                    .map(|place| SceneryRelease {
                        session,
                        join: number,
                        part: ReleasedPart::Place(place),
                    }),
            );
            if step != SceneryStep::Far {
                join.near_released = Some(now);
            }
            join.awaits_ping |= self.slots.sent(session, Sent::Scenery(now));
        }
    }

    fn end_joins(
        &mut self,
        blocked: &FxHashSet<PlayerSession>,
        out: &mut Vec<OutboundPlayerPacket>,
    ) {
        let now = self.slots.now();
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
            let mut ends = false;
            if player.is_some_and(PlayerColumns::is_view_sent) {
                ends = join.held.is_empty();
                if !ends {
                    match self.slots.take_spare(session) {
                        Turn::Held => ends = true,
                        Turn::Taken => {
                            out.push(probe(session, now));
                            ends = true;
                        }
                        Turn::Refused => join.since = now,
                    }
                }
            }
            ends |= now.wrapping_sub(join.since) >= MAX_WAIT_TICKS;
            if ends {
                release(ReleasedPart::All);
                if !join.held.is_empty() {
                    join.awaits_ping |= self.slots.sent(session, Sent::Scenery(now));
                }
            }
            if player.is_some() && mem::take(&mut join.awaits_ping) {
                release(ReleasedPart::Ping(ClientboundPing {
                    id: EdgePing::Scenery.id(now),
                }));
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
        change: impl FnOnce(&mut ChunkStream<ColumnChange>) -> StreamNeed,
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
        player.view.each_column(|column| {
            if player.state(column) != Some(ColumnState::Queued) {
                self.left.insert(DimColumn { dim, column });
            }
        });
        self.closed.insert(viewer(session), OnEqual::Keep);
    }

    fn leave_closed(&mut self) {
        if self.closed.is_empty() {
            return;
        }
        let closed = mem::take(&mut self.closed);
        self.slots
            .forget(|session| closed.contains(&viewer(session)));
        let mut left = mem::take(&mut self.left);
        for at in left.drain() {
            self.change_stream(at, |stream| stream.leave_all(&closed));
        }
        self.left = left;
    }

    pub fn close_dim(&mut self, dim: Entity) {
        let players = &self.players;
        self.slots.forget(|session| {
            players
                .get(&session)
                .is_some_and(|player| player.dim == dim)
        });
        self.players.retain(|_, player| player.dim != dim);
        self.feeds.remove_dim(dim);
        self.requests.remove(&dim);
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
            let mut player = PlayerColumns::new(dim, view);
            view.each_column(|column| {
                player.queued.insert(column);
            });
            self.players.insert(session, player);
            return;
        };
        let old = player.view;
        if old == view {
            return;
        }
        send_cache_view(Some(old), view, session, out);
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
    }

    fn take_version(&mut self, dim: Entity, version: ColumnVersion) {
        let at = DimColumn {
            dim,
            column: version.column,
        };
        self.feeds.publish(at, version.subscription, version.packet);
    }

    fn take_change(&mut self, dim: Entity, change: ColumnChange) {
        let at = DimColumn {
            dim,
            column: change.column,
        };
        if change.audience.is_logged() {
            self.change_stream(at, |stream| stream.log(&change, logged_bytes(&change)));
        }
        self.changes.push(DimChange { at, change });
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
        let Some(stream) = self.feeds.get(at) else {
            return;
        };
        let players = &self.players;
        let recipients: SmallVec<[PlayerSession; 2]> = stream
            .holders()
            .map(|holder| PlayerSession(holder.0))
            .filter(|&session| {
                change.audience.reaches(session, || {
                    players.get(&session).and_then(|player| player.position)
                })
            })
            .collect();
        if !recipients.is_empty() {
            out.push(OutboundPlayerPacket {
                target: PacketTarget::PlayerSet(recipients),
                data: change.payload,
            });
        }
    }

    pub fn take_dim(
        &mut self,
        dim: Entity,
        published: DimColumns,
        views_out: &mut Vec<OutboundPlayerPacket>,
    ) {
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
        for version in versions {
            self.take_version(dim, version);
        }
        for change in changes {
            self.take_change(dim, change);
        }
        self.acks.extend(acks);
    }

    pub fn send(
        &mut self,
        blocked: &FxHashSet<PlayerSession>,
        ticks: u32,
        out: &mut Vec<OutboundPlayerPacket>,
    ) {
        let mut sessions = mem::take(&mut self.sessions);
        let mut nearest = mem::take(&mut self.nearest);
        let mut picks = mem::take(&mut self.picks);
        self.begin_ticks(ticks);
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
            self.pick(session, &mut nearest, &mut picks);
        }
        for batch in picks.near.chunk_by(Picked::is_same_player) {
            self.send_near(batch, out);
        }
        self.release_scenery(SceneryStep::Near, blocked, out);
        self.release_scenery(SceneryStep::NearMaps, blocked, out);
        for batch in picks.far.chunk_by(Picked::is_same_player) {
            self.send_far(batch, out);
        }
        self.release_scenery(SceneryStep::Far, blocked, out);
        self.end_joins(blocked, out);
        sessions.clear();
        picks.near.clear();
        picks.far.clear();
        self.sessions = sessions;
        self.nearest = nearest;
        self.picks = picks;
    }

    pub fn take_requests(&mut self) -> impl Iterator<Item = DimRequests> + '_ {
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
        for column in nearest.iter().copied() {
            take_out(&mut player.queued, column);
            player.wanted.insert(column);
        }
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
        for column in nearest.drain(..) {
            let picked = if player.is_near(column) {
                &mut picks.near
            } else {
                &mut picks.far
            };
            picked.push(Picked {
                session,
                at: DimColumn { dim, column },
            });
        }
    }

    fn send_near(&mut self, batch: &[Picked], out: &mut Vec<OutboundPlayerPacket>) {
        let now = self.slots.now();
        if let Some(&Picked { session, .. }) = batch.first()
            && let Some(join) = self.joins.get_mut(&session.0)
            && !mem::replace(&mut join.is_probed, true)
        {
            out.push(probe(session, now));
        }
        self.send_batch(batch, out);
    }

    fn send_far(&mut self, batch: &[Picked], out: &mut Vec<OutboundPlayerPacket>) {
        let now = self.slots.now();
        if let Some(&Picked { session, .. }) = batch.first()
            && let Some(join) = self.joins.get_mut(&session.0)
            && let Some(player) = self.players.get(&session)
        {
            if join.near_released == Some(now) || join.holds_near(player) {
                return;
            }
            match self.slots.take(session) {
                Turn::Held => {}
                Turn::Taken => out.push(probe(session, now)),
                Turn::Refused => {
                    join.since = now;
                    return;
                }
            }
        }
        self.send_batch(batch, out);
    }

    fn send_batch(&mut self, picked: &[Picked], out: &mut Vec<OutboundPlayerPacket>) {
        let Some(&Picked { session, .. }) = picked.first() else {
            return;
        };
        let mut sends = 0u32;
        let mut batch_bytes = 0usize;
        for picked in picked {
            if batch_bytes >= MAX_BATCH_BYTES {
                break;
            }
            let first = sends == 0;
            let handed = self.feeds.hand_over(picked.at, viewer(session), |version| {
                let column = picked.at.column;
                batch_bytes = batch_bytes.saturating_add(version.byte_len());
                send_version(session, column, version, first, out);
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
            return;
        }
        out.push(to(
            session,
            PacketPayload::ChunkBatchFinished(ClientboundChunkBatchFinished {
                batch_size: VarInt(i32::try_from(sends).unwrap_or(i32::MAX)),
            }),
        ));
        if let Some(player) = self.players.get_mut(&session) {
            let batch = player.pacing.sent_batch(sends);
            self.slots.sent(session, Sent::Columns(batch));
        }
    }
}

fn probe(session: PlayerSession, tick: u32) -> OutboundPlayerPacket {
    to(
        session,
        PacketPayload::Ping(ClientboundPing {
            id: EdgePing::Probe.id(tick),
        }),
    )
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
    version: &StreamVersion<ColumnChange>,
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
            packet: version.bytes.clone(),
            life: PacketLife::Held,
        },
    ));
    for change in &version.changes {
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
    if old.is_none_or(|old| old.center != new.center) {
        out.push(to(
            session,
            PacketPayload::SetChunkCacheCenter(ClientboundSetChunkCacheCenter {
                x: VarInt(new.center.x),
                z: VarInt(new.center.z),
            }),
        ));
    }
    if old.is_none_or(|old| old.distance != new.distance) {
        out.push(to(
            session,
            PacketPayload::SetChunkCacheRadius(ClientboundChunkCacheRadius {
                radius: VarInt(i32::from(new.distance.saturating_sub(VIEW_MARGIN))),
            }),
        ));
    }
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
mod tests {
    use std::hash::BuildHasher;

    use super::*;
    use bevy_ecs::world::World as EcsWorld;
    use mcrs_minecraft_engine_bus::ColumnAudience;
    use mcrs_minecraft_protocol_clientbound::clientbound::{
        ClientboundBlockEvent, ClientboundBlockUpdate, ClientboundLevelEvent,
    };
    use mcrs_voxel::BlockPos;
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

    fn publish(views: &mut ColumnViews, dim: Entity, column: ColumnPos, packet: &'static [u8]) {
        views.take_version(
            dim,
            ColumnVersion {
                column,
                subscription: subscription(views, dim, column),
                packet: Bytes::from_static(packet),
            },
        );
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
        let mut out = Vec::new();
        views.send(&FxHashSet::default(), 1, &mut out);
        out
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
        let loads: Vec<(PlayerSession, ColumnPos, Bytes)> = send(&mut views)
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
            loads[0].2.as_ptr(),
            loads[2].2.as_ptr(),
            "both clients get the same bytes of the column"
        );
    }

    fn loaded(packets: &[OutboundPlayerPacket]) -> Vec<Bytes> {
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
        let pointers = |loads: &[Bytes]| loads.iter().map(|load| load.as_ptr()).collect::<Vec<_>>();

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
            views.send(&blocked, 1, &mut Vec::new());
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
        let version = |wanted| ColumnVersion {
            column: wanted,
            subscription: ids.iter().find(|(column, _)| *column == wanted).unwrap().1,
            packet: Bytes::from(vec![0; MAX_VERSION_BYTES * 3 / 8]),
        };

        views.take_version(dim, version(waited));
        for column in [old, young] {
            views.take_version(dim, version(column));
            views.send(&blocked, 1, &mut Vec::new());
            views.acknowledge_batch(taker, 9.0);
        }
        views.send(&blocked, 1, &mut Vec::new());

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
        let late = ColumnVersion {
            column,
            subscription: subscription(&views, dim, column),
            packet: Bytes::from_static(b"old"),
        };
        look(&mut views, dim, session, 1);
        look(&mut views, dim, session, 0);
        send(&mut views);

        views.take_version(dim, late);
        publish(&mut views, dim, column, b"new");

        assert_eq!(
            loaded(&send(&mut views)),
            [Bytes::from_static(b"new")],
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
    fn the_near_columns_of_a_player_go_while_another_player_waits_for_a_slot() {
        let dim = dim();
        let (old, new, holder) = (PlayerSession(1), PlayerSession(2), PlayerSession(3));
        let (far, near) = (ColumnPos::new(3, 0), ColumnPos::new(100, 0));
        let mut views = ColumnViews::default();
        let join = |views: &mut ColumnViews, session, x| {
            let view = Some(ChunkTrackingView::new(ColumnPos::new(x, 0), 4, 1));
            report(views, dim, vec![PlayerView { session, view }]);
            views.take_report(session, SceneryReport::Joined { join: 1 });
        };
        let send_columns = |views: &mut ColumnViews| -> Vec<(PacketTarget, ColumnPos)> {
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
        assert_eq!(views.slots.take(holder), Turn::Taken);
        views.slots.sent(holder, Sent::Columns(0));
        assert_eq!(send_columns(&mut views), [], "the only slot is taken");
        join(&mut views, new, 100);
        assert_eq!(send_columns(&mut views), [], "the only slot is taken");
        publish(&mut views, dim, near, b"column");
        assert_eq!(
            send_columns(&mut views),
            [(PacketTarget::SinglePlayer(new), near)]
        );
        views.slots.forget(|session| session == holder);
        assert_eq!(
            send_columns(&mut views),
            [(PacketTarget::SinglePlayer(old), far)]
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
