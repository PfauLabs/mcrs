use bevy_ecs::message::Message;

#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShutdownRequest;
