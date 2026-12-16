use bevy_ecs::component::Component;

#[derive(Component, Clone, Debug, PartialEq, Eq, Hash)]
pub struct MobAiState<A: Send + Sync + 'static>(pub A);
