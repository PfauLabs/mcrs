use bevy_ecs::entity::Entity;
use bevy_ecs::message::Message;
use mcrs_minecraft_protocol_field::Hand;
use mcrs_minecraft_protocol_field::SwingAnimationKind;

#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct MobSpawned {
    pub entity: Entity,
}

#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct MobSwung {
    pub entity: Entity,
    pub hand: Hand,
    pub animation: SwingAnimationKind,
    pub duration: i32,
}

impl MobSwung {
    #[must_use]
    pub const fn new(
        entity: Entity,
        hand: Hand,
        animation: SwingAnimationKind,
        duration: i32,
    ) -> Self {
        Self {
            entity,
            hand,
            animation,
            duration,
        }
    }
}
