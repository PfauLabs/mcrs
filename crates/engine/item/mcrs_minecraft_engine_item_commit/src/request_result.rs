use bevy_ecs::entity::Entity;
use bevy_ecs::event::EntityEvent;
use bevy_ecs::message::Message;
use mcrs_minecraft_engine_item_request::RequestId;

use crate::Refusal;

#[derive(Message, EntityEvent, Clone, Copy, Debug, PartialEq, Eq)]
pub struct RequestResult {
    #[event_target]
    pub holder: Entity,
    pub id: RequestId,
    pub outcome: Result<(), Refusal>,
}
