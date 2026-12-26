use bevy_ecs::entity::Entity;
use bevy_ecs::entity::EntityIndexSet;
use bevy_ecs::resource::Resource;

#[derive(Resource, Debug, Default)]
pub struct StrayedBodies(EntityIndexSet);

impl StrayedBodies {
    pub const DRIFT: f64 = 4.0;

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    #[must_use]
    pub fn contains(&self, body: Entity) -> bool {
        self.0.contains(&body)
    }

    pub fn entities(&self) -> impl Iterator<Item = Entity> {
        self.0.iter().copied()
    }

    pub fn insert(&mut self, body: Entity) {
        self.0.insert(body);
    }

    pub fn extend(&mut self, strayed: impl IntoIterator<Item = Entity>) {
        self.0.extend(strayed);
        self.0.sort_unstable();
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }
}
