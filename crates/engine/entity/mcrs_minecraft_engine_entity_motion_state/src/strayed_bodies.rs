use bevy_ecs::change_detection::Tick;
use bevy_ecs::entity::Entity;
use bevy_ecs::entity::EntityIndexSet;
use bevy_ecs::resource::Resource;

#[derive(Resource, Debug, Default)]
pub struct StrayedBodies {
    entities: EntityIndexSet,
    step: Tick,
}

impl StrayedBodies {
    pub const DRIFT: f64 = 1.0;

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entities.is_empty()
    }

    #[must_use]
    pub fn contains(&self, entity: Entity) -> bool {
        self.entities.contains(&entity)
    }

    pub fn entities(&self) -> impl Iterator<Item = Entity> {
        self.entities.iter().copied()
    }

    pub fn insert(&mut self, entity: Entity) {
        self.entities.insert(entity);
    }

    pub fn extend(&mut self, strayed: impl IntoIterator<Item = Entity>) {
        self.entities.extend(strayed);
        self.entities.sort_unstable();
    }

    pub fn stepped(&mut self, at: Tick) {
        self.step = at;
    }

    #[must_use]
    pub fn written_after_step(&self, written: Tick, now: Tick) -> bool {
        written.is_newer_than(self.step, now)
    }

    pub fn clear(&mut self) {
        self.entities.clear();
    }
}
