use bevy_ecs::entity::Entity;
use bevy_ecs::event::EntityEvent;
use bevy_ecs::message::Message;

use crate::InventoryActionKind;

#[derive(Message, EntityEvent, Clone, Debug)]
pub struct PlayerInventoryAction {
    #[event_target]
    pub player: Entity,
    pub kind: InventoryActionKind,
}
