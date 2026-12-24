use std::iter;

use bevy_ecs::entity::Entity;
use bytes::Bytes;
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, PacketPayload, PacketTarget, to_target};
use mcrs_minecraft_protocol::Result;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundTabList;
use mcrs_minecraft_replication::Listing;
use mcrs_minecraft_replication_codec::{
    ListedRow, RowProfile, UnlistedPlayer, changed_rows, full_rows, profile_rows, remove_packet,
    unlisted_packet,
};
use mcrs_minecraft_tab_list::{EntryName, Field, Fields, Packet, RowLatency, TabEntry, TextId};
use mcrs_minecraft_text::{RawText, Text};

use crate::tab_player::{TabPlayer, player_of};
use crate::tab_texts::{Frame, TabTexts, encoded};

pub(crate) struct Rows<'a, L> {
    pub(crate) players: &'a [TabPlayer],
    pub(crate) texts: &'a TabTexts,
    pub(crate) latency: &'a L,
}

impl<L: Fn(Entity) -> i32> Rows<'_, L> {
    pub(crate) fn player(&self, uuid: Uuid) -> Option<&TabPlayer> {
        player_of(self.players, uuid)
    }

    fn row(&self, entry: &TabEntry) -> Option<ListedRow<'_>> {
        let mut name = entry.look.name.and_then(|name| self.texts.get(name));
        let skin = entry.look.skin.and_then(|skin| self.texts.skin(skin));
        let profile = match entry.profile_name {
            EntryName::Player => RowProfile::Player(&self.player(entry.uuid)?.profile),
            EntryName::Empty => RowProfile::Made { skin },
            EntryName::EmptyOf(player) => {
                let player = self.player(player)?;
                name = name.or(Some(&player.plain_name));
                RowProfile::Made {
                    skin: skin.or(Some(&player.profile)),
                }
            }
        };
        Some(ListedRow {
            uuid: entry.uuid,
            profile,
            listing: Listing::Listed,
            game_mode: entry.look.game_mode,
            latency: match entry.look.latency {
                RowLatency::Fixed(latency) => latency,
                RowLatency::MeasuredOf(measured) => self
                    .player(measured)
                    .map_or(0, |player| (self.latency)(player.connection)),
            },
            display_name: name,
            order: entry.order,
            hat: entry.look.hat,
        })
    }

    fn unlisted<'p>(&self, player: &'p TabPlayer, target: &PacketTarget) -> ListedRow<'p> {
        ListedRow {
            uuid: player.uuid,
            profile: RowProfile::Player(&player.profile),
            listing: Listing::Unlisted,
            game_mode: player.unlisted_game_mode(target),
            latency: (self.latency)(player.connection),
            display_name: None,
            order: 0,
            hat: player.state.hat,
        }
    }

    pub(crate) fn full<'e>(
        &self,
        entries: impl Iterator<Item = &'e TabEntry> + Clone,
        unlisted: impl Iterator<Item = &'e TabPlayer> + Clone,
        target: &PacketTarget,
        packets: &mut Vec<OutboundPlayerPacket>,
    ) {
        let unlisted = unlisted.map(|player| self.unlisted(player, target));
        let rows = entries.filter_map(|entry| self.row(entry)).chain(unlisted);
        let sent = full_rows(rows, |packet| push(target, Ok(packet), packets));
        if let Err(error) = sent {
            push(target, Err(error), packets);
        }
    }

    pub(crate) fn profiles<'p>(
        &self,
        players: impl Iterator<Item = &'p TabPlayer> + Clone,
        target: &PacketTarget,
        packets: &mut Vec<OutboundPlayerPacket>,
    ) {
        let profiles = players.map(|player| &player.profile);
        let sent = profile_rows(profiles, |packet| push(target, Ok(packet), packets));
        if let Err(error) = sent {
            push(target, Err(error), packets);
        }
    }

    pub(crate) fn encode(
        &self,
        packet: Packet<'_>,
        target: &PacketTarget,
        packets: &mut Vec<OutboundPlayerPacket>,
    ) {
        let encoded = match packet {
            Packet::Unlist(players) => {
                let mut online = players
                    .iter()
                    .filter_map(|&uuid| self.player(uuid))
                    .map(|player| UnlistedPlayer {
                        uuid: player.uuid,
                        game_mode: player.unlisted_game_mode(target),
                    })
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
            Packet::Add(entries) => {
                return self.full(entries.iter(), iter::empty(), target, packets);
            }
        };
        push(target, encoded, packets);
    }

    pub(crate) fn own_game_mode(
        &self,
        player: &TabPlayer,
        packets: &mut Vec<OutboundPlayerPacket>,
    ) {
        let target = PacketTarget::SinglePlayer(player.session);
        let row = self.unlisted(player, &target);
        let fields = Fields::from_iter([Field::GameMode]);
        push(&target, changed_rows(fields, iter::once(row)), packets);
    }
}

pub(crate) fn frame_packet(frame: Frame, texts: &TabTexts) -> Option<PacketPayload> {
    let text = |id: Option<TextId>| -> Option<RawText<'static>> {
        match id.and_then(|id| texts.get(id)) {
            Some(text) => Some(text.clone()),
            None => encoded(&Text::text("")),
        }
    };
    Some(PacketPayload::TabList(ClientboundTabList {
        header: text(frame.header)?,
        footer: text(frame.footer)?,
    }))
}

pub(crate) fn push(
    target: &PacketTarget,
    encoded: Result<Bytes>,
    packets: &mut Vec<OutboundPlayerPacket>,
) {
    match encoded {
        Ok(packet) => packets.push(to_target(target.clone(), PacketPayload::PlayerInfo(packet))),
        Err(error) => tracing::warn!("a tab list packet did not encode: {error:#}"),
    }
}
