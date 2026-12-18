use alloc::string::String;
use alloc::vec::Vec;
use bevy_ecs::entity::Entity;
use bevy_ecs::resource::Resource;
use mcrs_minecraft_engine_entity::Transform;
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_pose::Dimensions;
use mcrs_minecraft_protocol::uuid::Uuid;

#[derive(Clone, Debug, PartialEq)]
pub struct RosterRow {
    pub dim: Entity,
    pub session: PlayerSession,
    pub uuid: Uuid,
    pub name: String,
    pub transform: Transform,
    pub mode: GameMode,
    pub dimensions: Dimensions,
    pub has_health: bool,
    pub experience_level: i32,
    pub experience_points: i32,
}

#[derive(Resource, Default)]
pub struct ForeignPlayers(pub Vec<RosterRow>);

impl ForeignPlayers {
    pub fn rows(&self) -> &[RosterRow] {
        &self.0
    }
}
