use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::Message;
use mcrs_minecraft_dimension_key::registry_keys::Dimension;
use mcrs_minecraft_entity_kind::kind;
use mcrs_minecraft_resource::ResourceKeyBuf;

use crate::physics::Transform;

#[derive(Component, Default)]
#[require(kind::Player)]
pub struct Player;

#[derive(Message, Clone, Debug)]
pub struct ChangeDimensionRequest {
    pub player: Entity,
    pub to: ResourceKeyBuf<Dimension>,
    pub transform: Transform,
    pub cause: DimensionChangeCause,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DimensionChangeCause {
    #[default]
    Travel,
    Respawn,
    Eviction,
}
