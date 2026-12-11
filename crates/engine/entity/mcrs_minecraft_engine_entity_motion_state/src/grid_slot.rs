use bevy_ecs::component::Component;
use mcrs_minecraft_collision_query::GridRow;

#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct GridSlot(pub Option<GridRow>);
