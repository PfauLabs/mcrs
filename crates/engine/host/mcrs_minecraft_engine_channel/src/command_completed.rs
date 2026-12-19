use bevy_ecs::message::Message;
use mcrs_command::End;
use mcrs_minecraft_engine_session::PlayerSession;

#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct CommandCompleted {
    pub output: PlayerSession,
    pub end: CommandEnd,
    pub successes: u32,
    pub handoffs: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommandEnd {
    Ran(End),
    Unparsed,
    Cancelled,
}
