use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::Message;
use mcrs_minecraft_dimension_key::registry_keys::Dimension;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_resource::ResourceKeyBuf;

use crate::physics::Transform;

#[derive(Component, Default)]
#[require(EntityType = EntityType::Player)]
pub struct Player;

#[derive(Message, Clone, Debug)]
pub struct ChangeDimensionRequest {
    pub player: Entity,
    pub to: ResourceKeyBuf<Dimension>,
    pub transform: Transform,
}
