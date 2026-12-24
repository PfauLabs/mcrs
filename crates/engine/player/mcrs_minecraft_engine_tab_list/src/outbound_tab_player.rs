use bevy_ecs::message::Message;
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_replication::Listing;

use crate::row_look::RowLook;

#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct OutboundTabPlayer {
    pub session: PlayerSession,
    pub game_mode: GameMode,
    pub listing: Listing,
    pub look: RowLook,
}
