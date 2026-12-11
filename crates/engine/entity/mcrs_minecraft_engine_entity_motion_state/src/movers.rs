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

    pub fn replace(&mut self, moved: impl IntoIterator<Item = Entity>) {
        let sorted = &mut self.0;
        sorted.clear();
        sorted.extend(moved);
        sorted.sort_unstable();
    }
}
