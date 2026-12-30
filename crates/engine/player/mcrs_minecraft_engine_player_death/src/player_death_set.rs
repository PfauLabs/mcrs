use bevy_ecs::schedule::SystemSet;

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PlayerDeathSet {
    Respawn,
    Describe,
    Notify,
    Announce,
}
