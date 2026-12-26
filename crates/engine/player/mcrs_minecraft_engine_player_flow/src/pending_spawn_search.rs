use bevy_ecs::component::Component;

#[derive(Component, Clone, Copy, Debug, Default)]
#[component(storage = "SparseSet")]
pub struct PendingSpawnSearch;
