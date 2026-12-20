use bevy_ecs::entity::Entity;
use bevy_ecs::message::Message;
use mcrs_minecraft_engine_session::PlayerSession;

#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct CommandCompleted {
    pub output: PlayerSession,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct LineId {
    pub dim: Entity,
    pub serial: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LineEnded {
    pub line: LineId,
    pub output: PlayerSession,
    pub handoffs: usize,
}
