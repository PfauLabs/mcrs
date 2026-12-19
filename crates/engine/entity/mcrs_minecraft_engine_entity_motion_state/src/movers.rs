use alloc::vec::Vec;

use bevy_ecs::entity::Entity;
use bevy_ecs::resource::Resource;

#[derive(Resource, Debug, Default)]
pub struct Movers(Vec<Entity>);

impl Movers {
    #[must_use]
    pub fn entities(&self) -> &[Entity] {
        &self.0
    }

    pub fn push(&mut self, entity: Entity) {
        self.0.push(entity);
    }

    pub fn extend(&mut self, moved: impl IntoIterator<Item = Entity>) {
        self.0.extend(moved);
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }

    pub fn sort(&mut self) {
        self.0.sort_unstable();
        self.0.dedup();
    }
}
