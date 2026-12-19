use bevy_ecs::entity::Entity;
use bevy_ecs::event::EntityEvent;

#[derive(EntityEvent, Clone, Copy, Debug, PartialEq, Eq)]
pub struct MenuOpened {
    #[event_target]
    pub viewer: Entity,
    pub menu: Entity,
}
