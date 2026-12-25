use std::cmp::Ordering;

use bevy_ecs::entity::Entity;
use mcrs_minecraft_engine_bus::PacketTarget;
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_engine_shared::RowSight;
use mcrs_minecraft_engine_tab_list::OutboundTabPlayer;
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_replication_codec::ListedProfile;
use mcrs_minecraft_tab_list::{Look, Packet, PlayerRow, RowEntry, RowLatency, TabViewer};
use mcrs_minecraft_text::{RawText, Text};

use crate::tab_nodes::{ListId, Views};
use crate::tab_texts::{Frame, HeldLook, TabTexts, encoded};

#[derive(Debug)]
pub struct NewTabPlayer {
    pub uuid: Uuid,
    pub connection: Entity,
    pub profile: ListedProfile,
    pub username: String,
    pub hat: bool,
    pub dimension: Entity,
    pub session_list: Option<Entity>,
    pub report: OutboundTabPlayer,
}

#[derive(Debug)]
pub(crate) struct TabPlayer {
    pub(crate) uuid: Uuid,
    pub(crate) session: PlayerSession,
    pub(crate) connection: Entity,
    pub(crate) profile: ListedProfile,
    pub(crate) username: Text,
    pub(crate) plain_name: RawText<'static>,
    pub(crate) name_place: usize,
    pub(crate) state: RowState,
    pub(crate) sight: RowSight,
    pub(crate) look: HeldLook,
    pub(crate) views: Views,
    pub(crate) list: Option<ListId>,
    pub(crate) client: ClientTab,
    pub(crate) left: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RowState {
    pub(crate) game_mode: GameMode,
    pub(crate) hat: bool,
}

#[derive(Debug, Default)]
pub(crate) struct ClientTab {
    pub(crate) list: Option<ListId>,
    pub(crate) game_mode: GameMode,
    pub(crate) frame: Frame,
    pub(crate) viewer: TabViewer,
    pub(crate) sight_changed: bool,
    pub(crate) greeted: bool,
}

impl TabPlayer {
    pub(crate) fn new(joiner: NewTabPlayer, texts: &mut TabTexts) -> Option<Self> {
        let NewTabPlayer {
            uuid,
            connection,
            profile,
            username,
            hat,
            dimension,
            session_list,
            report,
        } = joiner;
        let username = Text::text(username);
        let plain_name = encoded(&username)?;
        Some(Self {
            uuid,
            session: report.session,
            connection,
            profile,
            plain_name,
            username,
            name_place: 0,
            state: RowState {
                game_mode: report.game_mode,
                hat,
            },
            sight: report.sight,
            look: texts.hold(&report.look),
            views: Views {
                dimension,
                in_dimension: report.views,
                of_session: session_list,
            },
            list: None,
            client: ClientTab::default(),
            left: false,
        })
    }

    pub(crate) fn row(&self, child: Option<&HeldLook>, texts: &mut TabTexts) -> PlayerRow {
        let ping = child.and_then(HeldLook::ping).or_else(|| self.look.ping());
        let skin = child.and_then(HeldLook::skin).or_else(|| self.look.skin());
        let game_mode = child.and_then(HeldLook::game_mode);
        let game_mode = game_mode
            .or_else(|| self.look.game_mode())
            .unwrap_or(self.state.game_mode);
        PlayerRow {
            player: self.uuid,
            entry: if skin.is_some() || game_mode != self.state.game_mode {
                RowEntry::Made
            } else {
                RowEntry::Body
            },
            order: self.order(child),
            hidden: self.is_hidden(),
            look: Look {
                name: texts.player_name(child, &self.look, &self.username),
                skin,
                latency: ping.map_or(RowLatency::MeasuredOf(self.uuid), RowLatency::Fixed),
                game_mode,
                hat: self.state.hat,
            },
        }
    }

    pub(crate) fn compare_names(&self, other: &Self) -> Ordering {
        let [name, other_name] = [&self.username, &other.username].map(|name| {
            let name = name.collapse_to_string().unwrap_or_default();
            name.chars().flat_map(char::to_lowercase)
        });
        name.cmp(other_name).then(self.uuid.cmp(&other.uuid))
    }

    pub(crate) fn is_hidden(&self) -> bool {
        !self.sight.reasons.is_empty()
    }

    pub(crate) fn sees_row_of(&self, player: &Self) -> bool {
        self.uuid == player.uuid || self.sight.sees_row_of(&player.sight)
    }

    pub(crate) fn follows_its_list_at(&self, players: &[Uuid]) -> bool {
        let client = &self.client.viewer;
        self.sight.sees.is_empty() && players.iter().all(|uuid| client.follows_table_at(uuid))
    }

    pub(crate) fn follows_its_list(&self) -> bool {
        self.sight.sees.is_empty() && !self.is_hidden() && self.client.viewer.follows_table()
    }

    pub(crate) fn unlisted_game_mode(&self, target: &PacketTarget) -> GameMode {
        if *target == PacketTarget::SinglePlayer(self.session) {
            self.state.game_mode
        } else {
            GameMode::Survival
        }
    }

    pub(crate) fn takes(&self, packet: &Packet<'_>) -> bool {
        match packet {
            Packet::Unlist(players) => {
                self.state.game_mode == GameMode::Survival || !players.contains(&self.uuid)
            }
            _ => true,
        }
    }

    fn order(&self, child: Option<&HeldLook>) -> i32 {
        let order = child.and_then(HeldLook::order);
        order.or_else(|| self.look.order()).unwrap_or(0)
    }
}

pub(crate) fn player_of(players: &[TabPlayer], uuid: Uuid) -> Option<&TabPlayer> {
    let at = players
        .binary_search_by(|player| player.uuid.cmp(&uuid))
        .ok()?;
    players.get(at)
}
