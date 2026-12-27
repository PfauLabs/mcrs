use bevy_ecs::change_detection::Tick;
use bevy_ecs::entity::Entity;
use bevy_ecs::entity::EntityIndexSet;
use bevy_ecs::resource::Resource;

#[derive(Resource, Debug, Default)]
pub struct StrayedBodies {
    bodies: EntityIndexSet,
    step: Tick,
}

impl StrayedBodies {
    pub const DRIFT: f64 = 1.0;

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.bodies.is_empty()
    }

    #[must_use]
    pub fn contains(&self, body: Entity) -> bool {
        self.bodies.contains(&body)
    }

    pub fn entities(&self) -> impl Iterator<Item = Entity> {
        self.bodies.iter().copied()
    }

    pub fn insert(&mut self, body: Entity) {
        self.bodies.insert(body);
    }

    pub fn extend(&mut self, strayed: impl IntoIterator<Item = Entity>) {
        self.bodies.extend(strayed);
        self.bodies.sort_unstable();
    }

    pub fn stepped(&mut self, at: Tick) {
        self.step = at;
    }

    #[must_use]
    pub fn written_after_step(&self, written: Tick, now: Tick) -> bool {
        written.is_newer_than(self.step, now)
    }

    pub fn clear(&mut self) {
        self.bodies.clear();
    }
}
