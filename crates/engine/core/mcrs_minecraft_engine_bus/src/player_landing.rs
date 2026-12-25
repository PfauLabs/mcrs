use bevy_ecs::message::Message;
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundPlayerPosition;

#[derive(Message, Clone, Debug)]
pub struct PlayerLanding {
    pub session: PlayerSession,
    pub position: ClientboundPlayerPosition,
}
