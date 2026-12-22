use bevy_ecs::component::Component;
use mcrs_minecraft_replication::SpawnLook;

#[derive(Component, Clone, Debug, PartialEq)]
pub struct Appearance {
    pub look: SpawnLook,
}
