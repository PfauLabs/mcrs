use bevy_ecs::entity::Entity;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CellOutput<O> {
    pub cell: Entity,
    pub output: O,
}
