use core::cmp::Reverse;

use bevy_ecs::entity::Entity;
use bevy_ecs::resource::Resource;
use bytes::Bytes;
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, PacketPayload, PacketTarget, to, to_target};
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_engine_tab_list::{OutboundTabPlayer, TabFrame};
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_protocol::Result;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundTabList;
use mcrs_minecraft_replication::Listing;
use mcrs_minecraft_replication_codec::{
    ListedProfile, ListedRow, changed_rows, full_rows, remove_packet, unlisted_packet,
};
use mcrs_minecraft_tab_list::{
    Audience, Look, Packet, PlaceId, PlayerRow, RowLatency, TabContent, TabDiff, TabEntry,
    TabPatch, TabRows, TabScratch, TabTable, TabViewer, TextId, Viewer,
};
use smallvec::SmallVec;

use crate::tab_texts::TabTexts;

const ONLINE_PLAYERS: PlaceId = PlaceId(0);

#[derive(Debug)]
pub(crate) struct NewTabPlayer {
    pub(crate) uuid: Uuid,
    pub(crate) connection: Entity,
    pub(crate) profile: ListedProfile,
    pub(crate) hat: bool,
    pub(crate) report: OutboundTabPlayer,
}

#[derive(Debug)]
struct TabPlayer {
    uuid: Uuid,
    session: PlayerSession,
    connection: Entity,
    profile: ListedProfile,
    hat: bool,
    game_mode: GameMode,
    listing: Listing,
    name: Option<TextId>,
    order: i32,
    ping: Option<i32>,
    frame: Option<TabFrame>,
    viewer: TabViewer,
}

impl TabPlayer {
    fn row(&self) -> PlayerRow {
        PlayerRow {
            player: self.uuid,
            order: self.order,
            hidden: self.listing == Listing::Unlisted,
            look: Look {
                name: self.name,
                skin: None,
                latency: match self.ping {
                    Some(ping) => RowLatency::Fixed(ping),
                    None => RowLatency::MeasuredOf(self.uuid),
                },
                game_mode: self.game_mode,
                hat: self.hat,
            },
        }
    }

    fn patch(
        &mut self,
        table: &TabTable,
        diff: &TabDiff,
        scratch: &mut TabScratch,
        patch: &mut TabPatch,
    ) {
        let viewer = Viewer {
            id: self.uuid,
            sees: &[self.uuid],
        };
        self.viewer.patch(&viewer, table, diff, scratch, patch);
    }
}

#[derive(Debug, Default)]
struct VanillaList {
    content: TabContent,
    table: TabTable,
    diff: TabDiff,
    scratch: TabScratch,
    patch: TabPatch,
    rows: Vec<PlayerRow>,
    own: Vec<OutboundPlayerPacket>,
}

type Takers = SmallVec<[PlayerSession; 8]>;

#[derive(Resource, Debug, Default)]
pub(crate) struct TabLists {
    players: Vec<TabPlayer>,
    departed: Vec<Uuid>,
    texts: TabTexts,
    vanilla: VanillaList,
    stale: bool,
}

impl TabLists {
    pub(crate) fn holds(&self, session: PlayerSession) -> bool {
        self.players.iter().any(|player| player.session == session)
    }

    pub(crate) fn lists(&self, report: &OutboundTabPlayer) -> bool {
        self.players
            .iter()
            .any(|player| player.session == report.session && player.listing == report.listing)
    }

    pub(crate) fn join(
        &mut self,
        joiner: NewTabPlayer,
        latency: &impl Fn(Entity) -> i32,
        own: &mut Vec<OutboundPlayerPacket>,
        packets: &mut Vec<OutboundPlayerPacket>,
    ) {
        let NewTabPlayer {
            uuid,
            connection,
            profile,
            hat,
            report,
        } = joiner;
        self.leave(uuid);
        if self.departed.contains(&uuid) {
            self.remove_departed(latency, packets);
        }
        let session = report.session;
        let mut joiner = TabPlayer {
            uuid,
            session,
            connection,
            profile,
            hat,
            game_mode: GameMode::default(),
            listing: Listing::Listed,
            name: None,
            order: 0,
            ping: None,
            frame: None,
            viewer: TabViewer::default(),
        };
        let header = change(&mut joiner, &mut self.texts, &report).header;
        let at = self.players.partition_point(|player| player.uuid < uuid);
        self.players.insert(at, joiner);
        self.recompute();

        let mut whole = TabDiff::default();
        whole.compute(&TabRows::default(), self.vanilla.table.wanted());
        let VanillaList {
            table,
            scratch,
            patch,
            ..
        } = &mut self.vanilla;
        if let Some(joiner) = self.players.get_mut(at) {
            joiner.patch(table, &whole, scratch, patch);
        }
        let entries = whole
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
        rows.full(entries, &PacketTarget::SinglePlayer(session), own);
        own.extend(header);
        self.send(Some(session), latency, packets);
    }

    pub(crate) fn leave(&mut self, uuid: Uuid) {
        let Ok(at) = self
            .players
            .binary_search_by(|player| player.uuid.cmp(&uuid))
        else {
            return;
        };
        let left = self.players.remove(at);
        self.texts.replace(left.name, None);
        self.departed.push(uuid);
        self.stale = true;
    }

    pub(crate) fn remove_departed(
        &mut self,
        latency: &impl Fn(Entity) -> i32,
        packets: &mut Vec<OutboundPlayerPacket>,
    ) {
        if self.departed.is_empty() {
            return;
        }
        self.flush(latency, packets);
        let everyone: Takers = self.players.iter().map(|player| player.session).collect();
        for uuid in self.departed.drain(..) {
            if !everyone.is_empty() {
                let everyone = PacketTarget::PlayerSet(everyone.clone());
                push(&everyone, remove_packet(&[uuid]), packets);
            }
        }
    }

    pub(crate) fn change(
        &mut self,
        report: &OutboundTabPlayer,
        packets: &mut Vec<OutboundPlayerPacket>,
    ) {
        if let Some(player) = self
            .players
            .iter_mut()
            .find(|player| player.session == report.session)
        {
            let changed = change(player, &mut self.texts, report);
            self.stale |= changed.row;
            packets.extend(changed.header);
        }
    }

    pub(crate) fn show_hat(&mut self, connection: Entity, hat: bool) {
        if let Some(player) = self
            .players
            .iter_mut()
            .find(|player| player.connection == connection && player.hat != hat)
        {
            player.hat = hat;
            self.stale = true;
        }
    }

    pub(crate) fn flush(
        &mut self,
        latency: &impl Fn(Entity) -> i32,
        packets: &mut Vec<OutboundPlayerPacket>,
    ) {
        if self.stale {
            self.recompute();
            self.send(None, latency, packets);
        }
    }

    pub(crate) fn measure(
        &mut self,
        latency: &impl Fn(Entity) -> i32,
        packets: &mut Vec<OutboundPlayerPacket>,
    ) {
        self.flush(latency, packets);
        self.vanilla.diff.measure(self.vanilla.table.wanted());
        self.send(None, latency, packets);
    }

    fn recompute(&mut self) {
        self.stale = false;
        let VanillaList {
            content,
            table,
            diff,
            scratch,
            rows,
            ..
        } = &mut self.vanilla;
        rows.clear();
        rows.extend(self.players.iter().map(TabPlayer::row));
        rows.sort_by_key(|row| Reverse(row.order));
        if let Err(error) =
            content
                .run()
                .players(ONLINE_PLAYERS, Audience::Everyone, rows.drain(..))
        {
            tracing::error!("the online players did not enter the tab list: {error}");
        }
        table.compute(content, scratch);
        diff.compute(table.held(), table.wanted());
    }

    fn send(
        &mut self,
        joiner: Option<PlayerSession>,
        latency: &impl Fn(Entity) -> i32,
        packets: &mut Vec<OutboundPlayerPacket>,
    ) {
        let VanillaList {
            table,
            diff,
            scratch,
            patch,
            own,
            ..
        } = &mut self.vanilla;
        let mut takers: SmallVec<[Takers; 4]> = diff
            .changes()
            .packets()
            .map(|_| Takers::default())
            .collect();
        for at in 0..self.players.len() {
            let Some(player) = self.players.get_mut(at) else {
                continue;
            };
            let session = player.session;
            if joiner == Some(session) {
                continue;
            }
            player.patch(table, diff, scratch, patch);
            for (packet, takers) in diff.changes().packets().zip(&mut takers) {
                if patch.takes(&packet) {
                    takers.push(session);
                }
            }
            let rows = Rows {
                players: &self.players,
                texts: &self.texts,
                latency,
            };
            for packet in patch.own().packets() {
                rows.encode(packet, &PacketTarget::SinglePlayer(session), own);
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
        packets.append(own);
        table.commit();
    }
}

#[derive(Debug, Default)]
struct Changed {
    row: bool,
    header: Option<OutboundPlayerPacket>,
}

fn change(player: &mut TabPlayer, texts: &mut TabTexts, report: &OutboundTabPlayer) -> Changed {
    let held = player.row();
    player.game_mode = report.game_mode;
    player.listing = report.listing;
    player.name = texts.replace(player.name, report.look.name.as_ref());
    player.order = report.look.order;
    player.ping = report.look.ping;
    let row = player.row() != held;
    if player.frame == report.look.frame {
        return Changed { row, header: None };
    }
    player.frame.clone_from(&report.look.frame);
    let frame = player.frame.clone().or_else(TabFrame::blank);
    let header = frame.map(|TabFrame { header, footer }| {
        let list = ClientboundTabList { header, footer };
        to(player.session, PacketPayload::TabList(list))
    });
    Changed { row, header }
}

struct Rows<'a, L> {
    players: &'a [TabPlayer],
    texts: &'a TabTexts,
    latency: &'a L,
}

impl<L: Fn(Entity) -> i32> Rows<'_, L> {
    fn player(&self, uuid: Uuid) -> Option<&TabPlayer> {
        let at = self
            .players
            .binary_search_by(|player| player.uuid.cmp(&uuid))
            .ok()?;
        self.players.get(at)
    }

    fn row(&self, entry: &TabEntry) -> Option<ListedRow<'_>> {
        let player = self.player(entry.uuid)?;
        Some(ListedRow {
            uuid: entry.uuid,
            profile: &player.profile,
            game_mode: entry.look.game_mode,
            latency: match entry.look.latency {
                RowLatency::Fixed(latency) => latency,
                RowLatency::MeasuredOf(measured) => self
                    .player(measured)
                    .map_or(0, |player| (self.latency)(player.connection)),
            },
            display_name: entry.look.name.and_then(|name| self.texts.get(name)),
            order: entry.order,
            hat: entry.look.hat,
        })
    }

    fn full<'e>(
        &self,
        entries: impl Iterator<Item = &'e TabEntry> + Clone,
        target: &PacketTarget,
        packets: &mut Vec<OutboundPlayerPacket>,
    ) {
        let rows = entries.filter_map(|entry| self.row(entry));
        let sent = full_rows(rows, |packet| push(target, Ok(packet), packets));
        if let Err(error) = sent {
            push(target, Err(error), packets);
        }
    }

    fn encode(
        &self,
        packet: Packet<'_>,
        target: &PacketTarget,
        packets: &mut Vec<OutboundPlayerPacket>,
    ) {
        let encoded = match packet {
            Packet::Unlist(players) => {
                let mut online = players
                    .iter()
                    .copied()
                    .filter(|&uuid| self.player(uuid).is_some())
                    .peekable();
                if online.peek().is_none() {
                    return;
                }
                unlisted_packet(online)
            }
            Packet::Remove(players) => remove_packet(players),
            Packet::Update { fields, changes } => changed_rows(
                fields,
                changes.iter().filter_map(|change| self.row(&change.entry)),
            ),
            Packet::Add(entries) => return self.full(entries.iter(), target, packets),
        };
        push(target, encoded, packets);
    }
}

fn push(target: &PacketTarget, encoded: Result<Bytes>, packets: &mut Vec<OutboundPlayerPacket>) {
    match encoded {
        Ok(packet) => packets.push(to_target(target.clone(), PacketPayload::PlayerInfo(packet))),
        Err(error) => tracing::warn!("a tab list packet did not encode: {error:#}"),
    }
}
