use bevy_ecs::component::Component;
use mcrs_minecraft_replication::SpawnLook;

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ReportsEntries;

#[derive(Component, Clone, Debug, PartialEq)]
pub struct Appearance {
    pub look: SpawnLook,
}
