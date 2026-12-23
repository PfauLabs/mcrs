use bevy_ecs::entity::Entity;
use bevy_ecs::event::EntityEvent;
use mcrs_minecraft_text::Text;

#[derive(EntityEvent, Clone, Debug)]
pub struct Auth {
    pub entity: Entity,
    pub refusal: Option<Text>,
}

#[derive(EntityEvent, Clone, Debug)]
pub struct Login {
    pub entity: Entity,
    pub refusal: Option<Text>,
}

#[derive(EntityEvent, Clone, Copy, Debug)]
pub struct Join {
    pub entity: Entity,
}

#[derive(EntityEvent, Clone, Copy, Debug)]
pub struct Leave {
    pub entity: Entity,
}
