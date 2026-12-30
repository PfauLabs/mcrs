use bevy_ecs::component::Component;
use mcrs_minecraft_entity_kind::kind;

#[derive(Component, Default)]
#[require(kind::Player)]
pub struct Player;
