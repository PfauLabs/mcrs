use bevy_ecs::entity::Entity;
use mcrs_minecraft_engine_bus::PacketTarget;
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_engine_tab_list::OutboundTabPlayer;
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_replication::Listing;
use mcrs_minecraft_replication_codec::ListedProfile;
use mcrs_minecraft_tab_list::{Look, Packet, PlayerRow, RowLatency, TabViewer};
use mcrs_minecraft_text::{RawText, Text};

use crate::tab_nodes::{ListId, Views};
use crate::tab_texts::{Frame, HeldLook, TabTexts};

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
    pub(crate) state: RowState,
    pub(crate) look: HeldLook,
    pub(crate) views: Views,
    pub(crate) list: Option<ListId>,
    pub(crate) client: ClientTab,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RowState {
    pub(crate) game_mode: GameMode,
    pub(crate) listing: Listing,
    pub(crate) hat: bool,
}

#[derive(Debug, Default)]
pub(crate) struct ClientTab {
    pub(crate) list: Option<ListId>,
    pub(crate) game_mode: GameMode,
    pub(crate) frame: Frame,
    pub(crate) viewer: TabViewer,
}

impl TabPlayer {
    pub(crate) fn row(&self, child: Option<&HeldLook>, texts: &mut TabTexts) -> PlayerRow {
        let ping = child.and_then(HeldLook::ping).or_else(|| self.look.ping());
        PlayerRow {
            player: self.uuid,
            order: self.order(child),
            hidden: self.state.listing == Listing::Unlisted,
            look: Look {
                name: texts.player_name(child, &self.look, &self.username),
                skin: None,
                latency: ping.map_or(RowLatency::MeasuredOf(self.uuid), RowLatency::Fixed),
                game_mode: self.state.game_mode,
                hat: self.state.hat,
            },
        }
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
