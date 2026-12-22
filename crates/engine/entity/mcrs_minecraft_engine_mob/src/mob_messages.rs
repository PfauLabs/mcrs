use bevy_ecs::entity::Entity;
use bevy_ecs::message::Message;
use mcrs_minecraft_protocol_field::Hand;
use mcrs_minecraft_protocol_field::SwingAnimationKind;

#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct MobSpawned {
    pub entity: Entity,
}

#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct MobSwung {
    pub entity: Entity,
    pub hand: Hand,
    pub animation: SwingAnimationKind,
    pub duration: i32,
}
