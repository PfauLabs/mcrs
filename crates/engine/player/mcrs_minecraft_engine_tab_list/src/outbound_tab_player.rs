use bevy_ecs::entity::Entity;
use bevy_ecs::message::Message;
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_engine_shared::RowSight;
use mcrs_minecraft_game_mode::GameMode;

use crate::tab_look::TabLook;

#[derive(Message, Clone, Debug, PartialEq)]
pub struct OutboundTabPlayer {
    pub session: PlayerSession,
    pub game_mode: GameMode,
    pub sight: RowSight,
    pub look: TabLook,
    pub views: Option<Entity>,
}
