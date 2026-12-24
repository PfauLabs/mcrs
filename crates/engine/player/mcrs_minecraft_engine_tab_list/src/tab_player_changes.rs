use alloc::vec::Vec;

use bevy_ecs::entity::Entity;
use bevy_ecs::resource::Resource;

#[derive(Resource, Debug, Default)]
pub struct TabPlayerChanges(Vec<Entity>);

impl TabPlayerChanges {
    pub fn note(&mut self, player: Entity) {
        self.0.push(player);
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn drain(&mut self) -> impl Iterator<Item = Entity> {
        self.0.sort_unstable();
        self.0.dedup();
        self.0.drain(..)
    }
}
