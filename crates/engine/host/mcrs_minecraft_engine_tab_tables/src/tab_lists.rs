use std::collections::BTreeMap;
use std::mem;
use std::ops::Range;

use bevy_ecs::entity::Entity;
use bevy_ecs::resource::Resource;
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, PacketTarget, to, to_target};
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_engine_tab_list::{OutboundTabNode, OutboundTabPlayer, TabPlayers, TabSource};
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_item_shape::{IdNames, NameIds};
use mcrs_minecraft_numeric::{clear_scratch, kept_capacity};
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_replication_codec::remove_packet;
use mcrs_minecraft_tab_list::{
    LatencyIcon, Packet, TabContent, TabDiff, TabPatch, TabRows, TabScratch, TabTable, Viewer,
};
use rustc_hash::FxHashMap;
use smallvec::SmallVec;

use crate::latency_turns::LatencyTurns;
use crate::tab_fill::{Fill, SortedRow, shows};
use crate::tab_nodes::{ListId, TabNodes, TabWorld};
use crate::tab_player::{NewTabPlayer, RowState, TabPlayer, player_of};
use crate::tab_rows::{Rows, frame_packet, push};
use crate::tab_texts::{Frame, TabTexts};

type Takers = SmallVec<[PlayerSession; 2]>;

const MAX_EXACT_LATENCIES: usize = 256;
const MAX_HELD_JOINERS: usize = 8;
const IN_DIMENSION: TabSource = TabSource::Set(TabPlayers::Dimension);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum TableState {
    #[default]
    Stale,
    Fresh,
    Held,
}

#[derive(Debug, Default)]
struct ListTable {
    table: TabTable,
    state: TableState,
    sources: Vec<TabSource>,
    viewers: usize,
}

impl ListTable {
    fn move_viewer(&mut self) {
        if self.sources.contains(&TabSource::Set(TabPlayers::Viewers)) {
            self.state = TableState::Stale;
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Occasion {
    Change,
    Measurement,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct ViewMove {
    from: Option<ListId>,
    to: ListId,
    player: usize,
}

#[derive(Clone, Copy, Debug)]
struct FrameMove {
    to: Frame,
    session: PlayerSession,
}

#[derive(Debug, Default)]
struct Work {
    content: TabContent,
    diff: TabDiff,
    scratch: TabScratch,
    patch: TabPatch,
    seen: Vec<Uuid>,
    rows: Vec<SortedRow>,
    own: Vec<OutboundPlayerPacket>,
    moves: Vec<ViewMove>,
    frames: Vec<FrameMove>,
    entered: Vec<TabPlayer>,
    greeted: Vec<Uuid>,
}

impl Work {
    fn patch(
        &mut self,
        players: &mut [TabPlayer],
        viewer: usize,
        hidden: &[Uuid],
        table: &TabTable,
    ) {
        let Some(player) = players.get(viewer) else {
            return;
        };
        self.seen.clear();
        self.seen.push(player.uuid);
        if !player.sight.sees.is_empty() {
            let hidden = hidden.iter().copied().filter(|&uuid| uuid != player.uuid);
            self.seen.extend(hidden.filter(|&uuid| {
                player_of(players, uuid).is_some_and(|hidden| player.sees_row_of(hidden))
            }));
        }
        let Some(player) = players.get_mut(viewer) else {
            return;
        };
        let viewer = Viewer {
            id: player.uuid,
            sees: &self.seen,
        };
        let client = &mut player.client.viewer;
        client.patch(
            &viewer,
            table,
            &self.diff,
            &mut self.scratch,
            &mut self.patch,
        );
    }
}

#[derive(Resource, Debug, Default)]
pub struct TabLists {
    players: Vec<TabPlayer>,
    sessions: FxHashMap<PlayerSession, Uuid>,
    departed: Vec<Uuid>,
    hidden: Vec<Uuid>,
    revealed: Vec<Uuid>,
    new_seers: Vec<Uuid>,
    texts: TabTexts,
    nodes: TabNodes,
    tables: FxHashMap<ListId, ListTable>,
    turns: LatencyTurns,
    measured: Vec<Uuid>,
    changed: bool,
    unresolved: bool,
    work: Work,
}

impl TabLists {
    pub fn is_changed(&self) -> bool {
        self.changed || !self.measured.is_empty()
    }

    fn holds(&self, session: PlayerSession) -> bool {
        self.find(session).is_some()
    }

    pub fn join(
        &mut self,
        joiners: impl Iterator<Item = NewTabPlayer>,
        name_order: impl Iterator<Item = Uuid>,
        names: &(impl NameIds + IdNames),
        own: &mut Vec<OutboundPlayerPacket>,
        packets: &mut Vec<OutboundPlayerPacket>,
    ) {
        let mut entered = mem::take(&mut self.work.entered);
        for joiner in joiners {
            if self.holds(joiner.report.session) {
                continue;
            }
            self.leave(joiner.uuid);
            entered.extend(TabPlayer::new(joiner, &mut self.texts, names));
        }
        if !entered.is_empty() {
            self.admit(&mut entered, name_order, names, own, packets);
        }
        entered.shrink_to(MAX_HELD_JOINERS);
        self.work.entered = entered;
        self.release_spare();
    }

    fn admit(
        &mut self,
        entered: &mut Vec<TabPlayer>,
        name_order: impl Iterator<Item = Uuid>,
        names: &(impl NameIds + IdNames),
        own: &mut Vec<OutboundPlayerPacket>,
        packets: &mut Vec<OutboundPlayerPacket>,
    ) {
        if entered
            .iter()
            .any(|player| self.departed.contains(&player.uuid))
        {
            self.finish(names, packets);
        }
        let mut greeted = mem::take(&mut self.work.greeted);
        greeted.extend(entered.iter().map(|player| player.uuid));
        self.enter(entered, name_order);
        self.recompute(names);
        self.greet(&greeted, own);
        greeted.clear();
        self.work.greeted = greeted;
        self.send(Occasion::Change, packets);
        self.send_own_game_modes(packets);
        self.reveal(packets);
        self.commit();
        self.send_frames(packets);
    }

    fn enter(&mut self, entered: &mut Vec<TabPlayer>, name_order: impl Iterator<Item = Uuid>) {
        entered.sort_by_key(|player| player.uuid);
        entered.dedup_by(|later, kept| {
            let repeated = later.uuid == kept.uuid;
            if repeated {
                mem::swap(later, kept);
                self.texts.release(&later.look);
            }
            repeated
        });
        for player in entered.iter() {
            self.sessions.insert(player.session, player.uuid);
            self.turns.enter(player.uuid);
        }
        self.revealed
            .extend(entered.iter().map(|player| player.uuid));
        let needed = self.players.len().saturating_add(entered.len());
        if needed > self.players.capacity() {
            let step = entered.len().max(self.players.len() / 4);
            self.players.reserve_exact(step);
        }
        self.players.append(entered);
        self.players.sort_by_key(|player| player.uuid);
        place_names(&mut self.players, name_order);
        for at in 0..self.players.len() {
            if self
                .players
                .get(at)
                .is_some_and(|player| player.list.is_none())
            {
                self.resolve(at);
                self.mark(at, |_| true);
            }
        }
    }

    pub fn leave(&mut self, uuid: Uuid) {
        let Ok(at) = self
            .players
            .binary_search_by(|player| player.uuid.cmp(&uuid))
        else {
            return;
        };
        let Some(left) = self.players.get_mut(at).filter(|player| !player.left) else {
            return;
        };
        left.left = true;
        mark_shown(&mut self.tables, left, |_| true);
        if let Some(table) = left.list.and_then(|list| self.tables.get_mut(&list)) {
            table.viewers = table.viewers.saturating_sub(1);
        }
        self.sessions.remove(&left.session);
        self.turns.leave(uuid);
        self.texts.release(&left.look);
        self.departed.push(uuid);
        self.changed = true;
    }

    pub fn finish(
        &mut self,
        names: &(impl NameIds + IdNames),
        packets: &mut Vec<OutboundPlayerPacket>,
    ) {
        self.flush(names, packets);
        if self.departed.is_empty() {
            return;
        }
        let everyone: Takers = self.players.iter().map(|player| player.session).collect();
        if !everyone.is_empty() {
            let everyone = PacketTarget::PlayerSet(everyone);
            push(&everyone, remove_packet(&self.departed), packets);
        }
        self.departed.clear();
    }

    pub fn change(
        &mut self,
        dimension: Entity,
        report: &OutboundTabPlayer,
        names: &(impl NameIds + IdNames),
    ) {
        let Some(at) = self.find(report.session) else {
            return;
        };
        let Some(player) = self.players.get(at) else {
            return;
        };
        let moved = player.views.dimension != dimension;
        if moved {
            self.mark(at, |source| source == IN_DIMENSION);
        }
        let Some(player) = self.players.get_mut(at) else {
            return;
        };
        let frame = player.look.frame();
        let mut row_changed = self.texts.replace(&mut player.look, &report.look, names);
        self.changed |= player.look.frame() != frame;
        let state = RowState {
            game_mode: report.game_mode,
            hat: player.state.hat,
        };
        row_changed |= player.state != state;
        if player.sight.reasons != report.sight.reasons {
            row_changed = true;
            self.revealed.push(player.uuid);
            self.changed = true;
        }
        if player.sight.sees != report.sight.sees {
            player.client.sight_changed = true;
            self.new_seers.push(player.uuid);
            self.changed = true;
        }
        if player.sight != report.sight {
            player.sight.clone_from(&report.sight);
        }
        self.changed |= state.game_mode != player.client.game_mode;
        player.state = state;
        player.views.dimension = dimension;
        player.views.in_dimension = report.views;
        if row_changed || moved {
            self.mark(at, |source| row_changed || source == IN_DIMENSION);
        }
        self.resolve(at);
    }

    pub fn change_node(
        &mut self,
        world: TabWorld,
        report: OutboundTabNode,
        names: &(impl NameIds + IdNames),
    ) {
        let change = self.nodes.change(world, report, &mut self.texts, names);
        for list in change.lists.into_iter().flatten() {
            if let Some(table) = self.tables.get_mut(&ListId::Tree(list)) {
                table.state = TableState::Stale;
                self.changed = true;
            }
        }
        self.changed |= change
            .reframed
            .is_some_and(|list| self.tables.contains_key(&ListId::Tree(list)));
        self.unresolved |= change.moves_viewers;
        self.changed |= change.moves_viewers;
    }

    pub fn close(&mut self, dimension: Entity) {
        let world = TabWorld::Dimension(dimension);
        if self.nodes.close(world, &mut self.texts) {
            self.unresolved = true;
            self.changed = true;
        }
    }

    pub fn view_from_session(&mut self, session: PlayerSession, list: Option<Entity>) {
        if let Some(at) = self.find(session)
            && let Some(player) = self.players.get_mut(at)
        {
            player.views.of_session = list;
            self.resolve(at);
        }
    }

    pub fn show_hat(&mut self, session: PlayerSession, hat: bool) {
        if let Some(at) = self.find(session)
            && let Some(player) = self.players.get_mut(at)
            && player.state.hat != hat
        {
            player.state.hat = hat;
            self.mark(at, |_| true);
        }
    }

    pub fn flush(
        &mut self,
        names: &(impl NameIds + IdNames),
        packets: &mut Vec<OutboundPlayerPacket>,
    ) {
        if self.changed {
            self.recompute(names);
            self.send(Occasion::Change, packets);
            self.send_own_game_modes(packets);
            self.reveal(packets);
            self.commit();
            self.send_frames(packets);
        }
        if !self.measured.is_empty() {
            self.send(Occasion::Measurement, packets);
            self.measured.clear();
        }
        self.release_spare();
    }

    fn release_spare(&mut self) {
        let kept = kept_capacity(self.players.len(), self.players.capacity());
        if kept < self.players.capacity() {
            self.players.shrink_to(kept);
            self.sessions.shrink_to(kept);
            self.work = Work::default();
            for table in self.tables.values_mut() {
                table.table.release_spare();
            }
        }
    }

    pub fn measure_first(&mut self, session: PlayerSession) {
        if let Some(&player) = self.sessions.get(&session) {
            self.turns.answer_first(player);
        }
    }

    pub fn measure(&mut self, latency: &impl Fn(Entity) -> i32) {
        let exact = self.players.len() <= MAX_EXACT_LATENCIES;
        for uuid in self.turns.advance() {
            let at = self
                .players
                .binary_search_by(|player| player.uuid.cmp(&uuid));
            let player = at.ok().and_then(|at| self.players.get_mut(at));
            let Some(player) = player else { continue };
            let latency = latency(player.connection);
            let shown = player.shown_latency;
            let looks_new = exact || LatencyIcon::of(shown) != LatencyIcon::of(latency);
            if shown != latency && looks_new {
                player.shown_latency = latency;
                self.measured.push(uuid);
            }
        }
    }

    fn find(&self, session: PlayerSession) -> Option<usize> {
        let uuid = self.sessions.get(&session)?;
        self.players
            .binary_search_by(|player| player.uuid.cmp(uuid))
            .ok()
    }

    fn mark(&mut self, player: usize, through: impl Fn(TabSource) -> bool) {
        if let Some(player) = self.players.get(player) {
            self.changed |= mark_shown(&mut self.tables, player, through);
        }
    }

    fn resolve(&mut self, player: usize) {
        let Some(player) = self.players.get_mut(player) else {
            return;
        };
        let list = self.nodes.list_of(&player.views);
        if player.list == Some(list) {
            return;
        }
        let left = player.list.replace(list);
        if let Some(left) = left.and_then(|left| self.tables.get_mut(&left)) {
            left.viewers = left.viewers.saturating_sub(1);
            left.move_viewer();
        }
        let entered = self.tables.entry(list).or_default();
        entered.viewers = entered.viewers.saturating_add(1);
        entered.move_viewer();
        self.changed = true;
    }

    fn recompute(&mut self, names: &(impl NameIds + IdNames)) {
        self.players.retain(|player| !player.left);
        self.texts.sweep();
        if mem::take(&mut self.unresolved) {
            for player in 0..self.players.len() {
                self.resolve(player);
            }
        }
        self.changed = false;
        let hidden = self.players.iter().filter(|player| player.is_hidden());
        clear_scratch(&mut self.hidden);
        self.hidden.extend(hidden.map(|player| player.uuid));
        let Work {
            content,
            scratch,
            rows,
            ..
        } = &mut self.work;
        for (&list, table) in &mut self.tables {
            if table.state != TableState::Stale || table.viewers == 0 {
                continue;
            }
            let fill = Fill {
                list,
                nodes: &self.nodes,
                players: &self.players,
                texts: &mut self.texts,
                rows,
                sources: &mut table.sources,
            };
            let faults = fill.write(content, names);
            self.nodes.record_faults(list, faults);
            table.table.compute(content, scratch);
            table.state = TableState::Fresh;
        }
    }

    fn greet(&mut self, joiners: &[Uuid], own: &mut Vec<OutboundPlayerPacket>) {
        let nothing = TabRows::default();
        self.work.diff.compute(&nothing, &nothing);
        let mut shared: SmallVec<[(ListId, Range<usize>); 2]> = SmallVec::new();
        for &joiner in joiners {
            let joiner = self
                .players
                .binary_search_by(|player| player.uuid.cmp(&joiner));
            let Ok(joiner) = joiner else { continue };
            let Some(list) = self.players.get(joiner).and_then(|player| player.list) else {
                continue;
            };
            let Some(table) = self.tables.get(&list).map(|list| &list.table) else {
                continue;
            };
            self.work
                .patch(&mut self.players, joiner, &self.hidden, table);
            let Some(player) = self.players.get_mut(joiner) else {
                continue;
            };
            if mem::replace(&mut player.client.greeted, true) {
                continue;
            }
            let session = player.session;
            player.client.list = Some(list);
            player.client.game_mode = player.state.game_mode;
            let frame = player.look.frame().or(self.nodes.frame_of(list));
            let header = (frame != player.client.frame)
                .then(|| frame_packet(frame, &self.texts))
                .flatten();
            player.client.frame = frame;
            let Some(player) = self.players.get(joiner) else {
                continue;
            };
            let start = own.len();
            let is_shared = player.follows_its_list();
            let sent = shared.iter().find(|(sent, _)| is_shared && *sent == list);
            let rows = Rows {
                players: &self.players,
                texts: &self.texts,
            };
            let target = PacketTarget::SinglePlayer(session);
            if let Some((_, sent)) = sent {
                for at in sent.clone() {
                    let packet = own.get(at).map(|packet| to(session, packet.data.clone()));
                    own.extend(packet);
                }
            } else {
                let unlisted = self.players.iter().filter(|other| {
                    player.sees_row_of(other) && !has_row(player, &self.tables, &other.uuid)
                });
                let entries = player.client.viewer.rows(table);
                if is_shared {
                    rows.full(entries, unlisted, &PacketTarget::AllPlayers, own);
                    for packet in own.iter_mut().skip(start) {
                        packet.target.clone_from(&target);
                    }
                    shared.push((list, start..own.len()));
                } else {
                    rows.full(entries, unlisted, &target, own);
                }
            }
            if is_shared
                && player.state.game_mode != GameMode::Survival
                && !has_row(player, &self.tables, &player.uuid)
            {
                rows.own_game_mode(player, own);
            }
            own.extend(header.map(|header| to(session, header)));
        }
    }

    fn send(&mut self, occasion: Occasion, packets: &mut Vec<OutboundPlayerPacket>) {
        let mut moves = mem::take(&mut self.work.moves);
        let moved = self.players.iter().enumerate().filter_map(|(at, player)| {
            let to = player.list?;
            let from = player.client.list;
            let switches = from != Some(to);
            let takes = match occasion {
                Occasion::Change => {
                    switches
                        || player.client.sight_changed
                        || self.tables.get(&to)?.state == TableState::Fresh
                }
                Occasion::Measurement => !switches,
            };
            (takes && !player.client.greeted).then_some(ViewMove {
                from,
                to,
                player: at,
            })
        });
        moves.extend(moved);
        moves.sort_unstable();
        for group in moves.chunk_by(|a, b| a.from == b.from && a.to == b.to) {
            self.send_group(occasion, group, packets);
        }
        moves.clear();
        self.work.moves = moves;
        packets.append(&mut self.work.own);
    }

    fn send_own_game_modes(&mut self, packets: &mut Vec<OutboundPlayerPacket>) {
        let rows = Rows {
            players: &self.players,
            texts: &self.texts,
        };
        for player in &self.players {
            if player.client.game_mode != player.state.game_mode
                && !has_row(player, &self.tables, &player.uuid)
            {
                rows.own_game_mode(player, packets);
            }
        }
        for player in &mut self.players {
            player.client.game_mode = player.state.game_mode;
        }
    }

    fn reveal(&mut self, packets: &mut Vec<OutboundPlayerPacket>) {
        let Self {
            players,
            hidden,
            revealed,
            new_seers,
            texts,
            tables,
            ..
        } = self;
        if revealed.is_empty() && new_seers.is_empty() {
            return;
        }
        revealed.sort_unstable();
        revealed.dedup();
        let rows = Rows { players, texts };
        let mut sharing: BTreeMap<ListId, Takers> = BTreeMap::new();
        for viewer in players.iter() {
            let Some(list) = viewer.list.filter(|_| !viewer.client.greeted) else {
                continue;
            };
            if !new_seers.contains(&viewer.uuid) && viewer.follows_its_list_at(revealed) {
                sharing.entry(list).or_default().push(viewer.session);
                continue;
            }
            let sees_more = new_seers.contains(&viewer.uuid);
            let hidden = hidden.iter().filter(|_| sees_more);
            let hidden = hidden.filter(|uuid| revealed.binary_search(uuid).is_err());
            let missing = revealed.iter().chain(hidden).filter_map(|&uuid| {
                let player = rows.player(uuid)?;
                let missing = uuid != viewer.uuid
                    && viewer.sees_row_of(player)
                    && !has_row(viewer, tables, &uuid);
                missing.then_some(player)
            });
            rows.profiles(
                missing,
                &PacketTarget::SinglePlayer(viewer.session),
                packets,
            );
        }
        for (list, takers) in sharing {
            let Some(list) = tables.get(&list) else {
                continue;
            };
            let missing = revealed.iter().filter_map(|&uuid| {
                let player = rows.player(uuid).filter(|player| !player.is_hidden())?;
                let missing = list.table.wanted().get(&uuid).is_none();
                missing.then_some(player)
            });
            rows.profiles(missing, &PacketTarget::PlayerSet(takers), packets);
        }
        clear_scratch(revealed);
        clear_scratch(new_seers);
    }

    fn commit(&mut self) {
        self.tables.retain(|_, table| {
            if table.state == TableState::Fresh {
                table.table.commit();
                table.state = TableState::Held;
            }
            table.viewers > 0
        });
    }

    fn send_group(
        &mut self,
        occasion: Occasion,
        group: &[ViewMove],
        packets: &mut Vec<OutboundPlayerPacket>,
    ) {
        let work = &mut self.work;
        let Some(&ViewMove { from, to, .. }) = group.first() else {
            return;
        };
        let Some(table) = self.tables.get(&to).map(|to| &to.table) else {
            return;
        };
        let nothing = TabRows::default();
        match occasion {
            Occasion::Change => {
                let from = from.and_then(|from| self.tables.get(&from));
                let held = from.map_or(&nothing, |from| from.table.held());
                work.diff.compute(held, table.wanted());
            }
            Occasion::Measurement => work.diff.measure(table.wanted(), &self.measured),
        }
        let mut takers: SmallVec<[Takers; 4]> = work
            .diff
            .changes()
            .packets()
            .map(|_| Takers::default())
            .collect();
        for viewer in group {
            let Some(player) = self.players.get_mut(viewer.player) else {
                continue;
            };
            let session = player.session;
            player.client.list = Some(to);
            player.client.sight_changed = false;
            work.patch(&mut self.players, viewer.player, &self.hidden, table);
            let Work {
                diff, patch, own, ..
            } = &mut *work;
            let rows = Rows {
                players: &self.players,
                texts: &self.texts,
            };
            let target = PacketTarget::SinglePlayer(session);
            let player = self.players.get(viewer.player);
            let takes = |packet: &Packet<'_>| player.is_some_and(|player| player.takes(packet));
            for (packet, takers) in diff.changes().packets().zip(&mut takers) {
                if !patch.takes(&packet) {
                    continue;
                }
                if takes(&packet) {
                    takers.push(session);
                } else {
                    rows.encode(packet, &target, own);
                }
            }
            for packet in patch.own().packets() {
                rows.encode(packet, &target, own);
            }
        }
        let rows = Rows {
            players: &self.players,
            texts: &self.texts,
        };
        for (packet, takers) in work.diff.changes().packets().zip(takers) {
            if !takers.is_empty() {
                rows.encode(packet, &PacketTarget::PlayerSet(takers), packets);
            }
        }
    }

    fn send_frames(&mut self, packets: &mut Vec<OutboundPlayerPacket>) {
        let frames = &mut self.work.frames;
        for player in &mut self.players {
            player.client.greeted = false;
            let Some(list) = player.list else { continue };
            let to = player.look.frame().or(self.nodes.frame_of(list));
            if to != player.client.frame {
                player.client.frame = to;
                let session = player.session;
                frames.push(FrameMove { to, session });
            }
        }
        frames.sort_by_key(|frame| frame.to);
        for group in frames.chunk_by(|a, b| a.to == b.to) {
            let packet = group
                .first()
                .and_then(|frame| frame_packet(frame.to, &self.texts));
            if let Some(packet) = packet {
                let viewers = group.iter().map(|frame| frame.session).collect();
                packets.push(to_target(PacketTarget::PlayerSet(viewers), packet));
            }
        }
        frames.clear();
    }
}

fn place_names(players: &mut [TabPlayer], name_order: impl Iterator<Item = Uuid>) {
    for player in players.iter_mut() {
        player.name_place = usize::MAX;
    }
    let mut next = 0_usize;
    for uuid in name_order {
        if let Ok(at) = players.binary_search_by_key(&uuid, |player| player.uuid)
            && let Some(player) = players.get_mut(at)
        {
            player.name_place = next;
            next = next.saturating_add(1);
        }
    }
    for player in players {
        if player.name_place == usize::MAX {
            player.name_place = next;
            next = next.saturating_add(1);
        }
    }
}

fn mark_shown(
    tables: &mut FxHashMap<ListId, ListTable>,
    player: &TabPlayer,
    through: impl Fn(TabSource) -> bool,
) -> bool {
    let mut marked = false;
    for (&list, table) in tables {
        let mut sources = table.sources.iter();
        if sources.any(|&source| through(source) && shows(source, list, player)) {
            table.state = TableState::Stale;
            marked = true;
        }
    }
    marked
}

fn has_row(viewer: &TabPlayer, tables: &FxHashMap<ListId, ListTable>, player: &Uuid) -> bool {
    let table = viewer.list.and_then(|list| tables.get(&list));
    table.is_some_and(|table| {
        let client = &viewer.client.viewer;
        client.row(&table.table, player).is_some()
    })
}
