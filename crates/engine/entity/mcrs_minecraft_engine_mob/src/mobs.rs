use bevy_ecs::component::Component;
use bevy_ecs::schedule::SystemSet;
use mcrs_minecraft_motion_state::Transform;

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[require(Transform)]
pub struct Mob;

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MobPublish;
