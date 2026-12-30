use bevy_ecs::component::Component;

#[derive(Component, Clone, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct MobAiState<A: Send + Sync + 'static>(pub A);
