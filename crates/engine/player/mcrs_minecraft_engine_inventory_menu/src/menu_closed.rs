use bevy_ecs::entity::Entity;
use bevy_ecs::event::EntityEvent;

use crate::CloseOrigin;

#[derive(EntityEvent, Clone, Copy, Debug, PartialEq, Eq)]
pub struct MenuClosed {
    #[event_target]
    pub viewer: Entity,
    pub menu: Entity,
    pub origin: CloseOrigin,
}
