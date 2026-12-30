use bevy_ecs::entity::Entity;
use bevy_ecs::resource::Resource;

#[derive(Resource, Debug, Default)]
pub struct TabPlayerChanges(ChangeQueue);

impl TabPlayerChanges {
    pub fn note(&mut self, player: Entity) {
        self.0.0.push(player);
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.0.is_empty()
    }

    pub fn drain(&mut self) -> impl Iterator<Item = Entity> {
        self.0.drain()
    }
}

#[derive(Resource, Debug, Default)]
pub(crate) struct TabNodeChanges(ChangeQueue);

impl TabNodeChanges {
    pub(crate) fn note(&mut self, node: Entity) {
        self.0.0.push(node);
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.0.0.is_empty()
    }

    pub(crate) fn drain(&mut self) -> impl Iterator<Item = Entity> {
        self.0.drain()
    }
}

#[derive(Debug, Default)]
struct ChangeQueue(Vec<Entity>);

impl ChangeQueue {
    fn drain(&mut self) -> impl Iterator<Item = Entity> {
        self.0.sort_unstable();
        self.0.dedup();
        self.0.drain(..)
    }
}
