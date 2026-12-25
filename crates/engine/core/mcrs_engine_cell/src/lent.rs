use bevy_ecs::entity::Entity;

#[derive(Debug)]
pub struct Lent<W> {
    pub(crate) cell: Entity,
    pub(crate) world: W,
}

impl<W> Lent<W> {
    pub fn world_mut(&mut self) -> &mut W {
        &mut self.world
    }
}
