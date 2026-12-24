use std::{iter, mem};

use bevy_ecs::entity::Entity;
use bevy_ecs::resource::Resource;
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, PacketTarget, to, to_target};
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_engine_tab_list::{OutboundTabNode, OutboundTabPlayer, TabPlayers};
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_replication::Listing;
use mcrs_minecraft_replication_codec::remove_packet;
use mcrs_minecraft_tab_list::{
    Packet, PlayerRow, TabContent, TabDiff, TabPatch, TabRows, TabScratch, TabTable, Viewer,
};
use mcrs_minecraft_text::Text;
use rustc_hash::FxHashMap;
use smallvec::SmallVec;

use crate::tab_fill::{Fill, shows};
use crate::tab_nodes::{ListId, TabNodes, TabWorld, Views};
use crate::tab_player::{ClientTab, NewTabPlayer, RowState, TabPlayer};
use crate::tab_rows::{Rows, frame_packet, push};
use crate::tab_texts::{Frame, TabTexts, encoded};

type Takers = SmallVec<[PlayerSession; 8]>;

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
    sources: Vec<TabPlayers>,
    viewers: usize,
}

impl ListTable {
    fn move_viewer(&mut self) {
        if self.sources.contains(&TabPlayers::Viewers) {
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
    rows: Vec<PlayerRow>,
    own: Vec<OutboundPlayerPacket>,
    moves: Vec<ViewMove>,
    frames: Vec<FrameMove>,
}

#[derive(Resource, Debug, Default)]
pub struct TabLists {
    players: Vec<TabPlayer>,
    departed: Vec<Uuid>,
    revealed: Vec<Uuid>,
    texts: TabTexts,
    nodes: TabNodes,
    tables: FxHashMap<ListId, ListTable>,
    changed: bool,
    unresolved: bool,
    work: Work,
}

impl TabLists {
    pub fn is_changed(&self) -> bool {
        self.changed
    }

    pub fn holds(&self, session: PlayerSession) -> bool {
        self.find(session).is_some()
    }

    pub fn lists(&self, report: &OutboundTabPlayer) -> bool {
        self.players.iter().any(|player| {
            player.session == report.session && player.state.listing == report.listing
        })
    }

    pub fn join(
        &mut self,
        joiner: NewTabPlayer,
        latency: &impl Fn(Entity) -> i32,
        own: &mut Vec<OutboundPlayerPacket>,
        packets: &mut Vec<OutboundPlayerPacket>,
    ) {
        let uuid = joiner.uuid;
        self.leave(uuid);
        if self.departed.contains(&uuid) {
            self.finish(latency, packets);
        }
        let username = Text::text(joiner.username);
        let Some(plain_name) = encoded(&username) else {
            return;
        };
        let report = joiner.report;
        let session = report.session;
        let player = TabPlayer {
            uuid,
            session,
            connection: joiner.connection,
            profile: joiner.profile,
            username,
            plain_name,
            state: RowState {
                game_mode: report.game_mode,
                listing: report.listing,
                hat: joiner.hat,
            },
            look: self.texts.hold(&report.look),
            views: Views {
                dimension: joiner.dimension,
                in_dimension: report.views,
                of_session: joiner.session_list,
            },
            list: None,
            client: ClientTab::default(),
        };
        let at = self.players.partition_point(|player| player.uuid < uuid);
        if player.state.listing == Listing::Listed {
            self.revealed.push(uuid);
        }
        self.players.insert(at, player);
        self.resolve(at);
        self.mark(at, |_| true);
        self.recompute();
        self.greet(at, latency, own);
        self.send(Occasion::Change, Some(session), latency, packets);
        self.send_own_game_modes(latency, packets);
        self.reveal(Some(session), latency, packets);
        self.commit();
        self.send_frames(packets);
    }

    pub fn leave(&mut self, uuid: Uuid) {
        let Some(left) = self
            .players
            .extract_if(.., |player| player.uuid == uuid)
            .next()
        else {
            return;
        };
        mark_shown(&mut self.tables, &left, |_| true);
        if let Some(table) = left.list.and_then(|list| self.tables.get_mut(&list)) {
            table.viewers = table.viewers.saturating_sub(1);
        }
        self.texts.release(&left.look);
        self.departed.push(uuid);
        self.changed = true;
    }

    pub fn finish(
        &mut self,
        latency: &impl Fn(Entity) -> i32,
        packets: &mut Vec<OutboundPlayerPacket>,
    ) {
        self.flush(latency, packets);
        if self.departed.is_empty() {
            return;
        }
        let everyone: Takers = self.players.iter().map(|player| player.session).collect();
        for uuid in self.departed.drain(..) {
            if !everyone.is_empty() {
                let everyone = PacketTarget::PlayerSet(everyone.clone());
                push(&everyone, remove_packet(&[uuid]), packets);
            }
        }
    }

    pub fn change(&mut self, dimension: Entity, report: &OutboundTabPlayer) {
        let Some(at) = self.find(report.session) else {
            return;
        };
        let Some(player) = self.players.get(at) else {
            return;
        };
        let moved = player.views.dimension != dimension;
        if moved {
            self.mark(at, |set| set == TabPlayers::Dimension);
        }
        let Some(player) = self.players.get_mut(at) else {
            return;
        };
        let frame = player.look.frame();
        let mut row_changed = self.texts.replace(&mut player.look, &report.look);
        self.changed |= player.look.frame() != frame;
        let state = RowState {
            game_mode: report.game_mode,
            listing: report.listing,
            hat: player.state.hat,
        };
        row_changed |= player.state != state;
        if (player.state.listing, state.listing) == (Listing::Unlisted, Listing::Listed) {
            self.revealed.push(player.uuid);
            self.changed = true;
        }
        self.changed |= state.game_mode != player.client.game_mode;
        player.state = state;
        player.views.dimension = dimension;
        player.views.in_dimension = report.views;
        if row_changed || moved {
            self.mark(at, |set| row_changed || set == TabPlayers::Dimension);
        }
        self.resolve(at);
    }

    pub fn change_node(&mut self, world: TabWorld, report: OutboundTabNode) {
        let change = self.nodes.change(world, report, &mut self.texts);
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

    pub fn show_hat(&mut self, connection: Entity, hat: bool) {
        let at = self
            .players
            .iter()
            .position(|player| player.connection == connection && player.state.hat != hat);
        if let Some(at) = at
            && let Some(player) = self.players.get_mut(at)
        {
            player.state.hat = hat;
            self.mark(at, |_| true);
        }
    }

    pub fn flush(
        &mut self,
        latency: &impl Fn(Entity) -> i32,
        packets: &mut Vec<OutboundPlayerPacket>,
    ) {
        if self.changed {
            self.recompute();
            self.send(Occasion::Change, None, latency, packets);
            self.send_own_game_modes(latency, packets);
            self.reveal(None, latency, packets);
            self.commit();
            self.send_frames(packets);
        }
    }

    pub fn measure(
        &mut self,
        latency: &impl Fn(Entity) -> i32,
        packets: &mut Vec<OutboundPlayerPacket>,
    ) {
        self.send(Occasion::Measurement, None, latency, packets);
    }

    fn find(&self, session: PlayerSession) -> Option<usize> {
        self.players
            .iter()
            .position(|player| player.session == session)
    }

    fn mark(&mut self, player: usize, through: impl Fn(TabPlayers) -> bool) {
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

    fn recompute(&mut self) {
        self.texts.sweep();
        if mem::take(&mut self.unresolved) {
            for player in 0..self.players.len() {
                self.resolve(player);
            }
        }
        self.changed = false;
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
            let faults = fill.write(content);
            self.nodes.record_faults(list, faults);
            table.table.compute(content, scratch);
            table.state = TableState::Fresh;
        }
    }

    fn greet(
        &mut self,
        joiner: usize,
        latency: &impl Fn(Entity) -> i32,
        own: &mut Vec<OutboundPlayerPacket>,
    ) {
        let Work {
            diff,
            scratch,
            patch,
            ..
        } = &mut self.work;
        let Some(player) = self.players.get_mut(joiner) else {
            return;
        };
        let session = player.session;
        let Some((list, table)) = player
            .list
            .and_then(|list| Some((list, &self.tables.get(&list)?.table)))
        else {
            return;
        };
        diff.compute(&TabRows::default(), table.wanted());
        patch_client(player, table, diff, scratch, patch);
        player.client.list = Some(list);
        player.client.game_mode = player.state.game_mode;
        let frame = player.look.frame().or(self.nodes.frame_of(list));
        let header = (frame != player.client.frame)
            .then(|| frame_packet(frame, &self.texts))
            .flatten();
        player.client.frame = frame;
        let Some(joiner) = self.players.get(joiner) else {
            return;
        };
        let entries = diff
            .changes()
            .packets()
            .filter(|packet| patch.takes(packet))
            .chain(patch.own().packets())
            .filter_map(|packet| match packet {
                Packet::Add(entries) => Some(entries),
                _ => None,
            })
            .flatten();
        let rows = Rows {
            players: &self.players,
            texts: &self.texts,
            latency,
        };
        let unlisted = self.players.iter().filter(|other| {
            let known = other.state.listing == Listing::Listed || other.session == session;
            known && !has_row(joiner, &self.tables, &other.uuid)
        });
        let target = PacketTarget::SinglePlayer(session);
        rows.full(entries, unlisted, &target, own);
        own.extend(header.map(|header| to(session, header)));
    }

    fn send(
        &mut self,
        occasion: Occasion,
        joiner: Option<PlayerSession>,
        latency: &impl Fn(Entity) -> i32,
        packets: &mut Vec<OutboundPlayerPacket>,
    ) {
        let mut moves = mem::take(&mut self.work.moves);
        let moved = self.players.iter().enumerate().filter_map(|(at, player)| {
            let to = player.list?;
            let from = player.client.list;
            let switches = from != Some(to);
            let takes = match occasion {
                Occasion::Change => switches || self.tables.get(&to)?.state == TableState::Fresh,
                Occasion::Measurement => !switches,
            };
            (takes && joiner != Some(player.session)).then_some(ViewMove {
                from,
                to,
                player: at,
            })
        });
        moves.extend(moved);
        moves.sort_unstable();
        for group in moves.chunk_by(|a, b| a.from == b.from && a.to == b.to) {
            self.send_group(occasion, group, latency, packets);
        }
        moves.clear();
        self.work.moves = moves;
        packets.append(&mut self.work.own);
    }

    fn send_own_game_modes(
        &mut self,
        latency: &impl Fn(Entity) -> i32,
        packets: &mut Vec<OutboundPlayerPacket>,
    ) {
        let rows = Rows {
            players: &self.players,
            texts: &self.texts,
            latency,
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

    fn reveal(
        &mut self,
        joiner: Option<PlayerSession>,
        latency: &impl Fn(Entity) -> i32,
        packets: &mut Vec<OutboundPlayerPacket>,
    ) {
        let rows = Rows {
            players: &self.players,
            texts: &self.texts,
            latency,
        };
        for uuid in self.revealed.drain(..) {
            let Some(player) = rows.player(uuid) else {
                continue;
            };
            if player.state.listing == Listing::Unlisted {
                continue;
            }
            let takers: Takers = self
                .players
                .iter()
                .filter(|viewer| viewer.uuid != uuid && joiner != Some(viewer.session))
                .filter(|viewer| !has_row(viewer, &self.tables, &uuid))
                .map(|viewer| viewer.session)
                .collect();
            if !takers.is_empty() {
                let target = PacketTarget::PlayerSet(takers);
                rows.full(iter::empty(), iter::once(player), &target, packets);
            }
        }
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
        latency: &impl Fn(Entity) -> i32,
        packets: &mut Vec<OutboundPlayerPacket>,
    ) {
        let Work {
            diff,
            scratch,
            patch,
            own,
            ..
        } = &mut self.work;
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
                diff.compute(held, table.wanted());
            }
            Occasion::Measurement => diff.measure(table.wanted()),
        }
        let mut takers: SmallVec<[Takers; 4]> = diff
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
            patch_client(player, table, diff, scratch, patch);
            let rows = Rows {
                players: &self.players,
                texts: &self.texts,
                latency,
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
            latency,
        };
        for (packet, takers) in diff.changes().packets().zip(takers) {
            if !takers.is_empty() {
                rows.encode(packet, &PacketTarget::PlayerSet(takers), packets);
            }
        }
    }

    fn send_frames(&mut self, packets: &mut Vec<OutboundPlayerPacket>) {
        let frames = &mut self.work.frames;
        for player in &mut self.players {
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

fn mark_shown(
    tables: &mut FxHashMap<ListId, ListTable>,
    player: &TabPlayer,
    through: impl Fn(TabPlayers) -> bool,
) -> bool {
    let mut marked = false;
    for (&list, table) in tables {
        let mut sources = table.sources.iter();
        if sources.any(|&set| through(set) && shows(set, list, player)) {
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

fn patch_client(
    player: &mut TabPlayer,
    table: &TabTable,
    diff: &TabDiff,
    scratch: &mut TabScratch,
    patch: &mut TabPatch,
) {
    let viewer = Viewer {
        id: player.uuid,
        sees: &[player.uuid],
    };
    let client = &mut player.client.viewer;
    client.patch(&viewer, table, diff, scratch, patch);
}
