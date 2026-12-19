use bevy_ecs::entity::Entity;
use bevy_ecs::message::Message;
use mcrs_minecraft_engine_item_request::RequestId;

use crate::Refusal;

#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct RequestResult {
    pub holder: Entity,
    pub id: RequestId,
    pub outcome: Result<(), Refusal>,
}
