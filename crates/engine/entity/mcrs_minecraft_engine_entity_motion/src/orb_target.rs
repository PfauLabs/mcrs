use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::component::Component;
use bevy_ecs::query::Without;
use bevy_ecs::system::Populated;
use bevy_ecs::world::Ref;
use glam::DVec3;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_entity::Transform;
use mcrs_minecraft_engine_entity_motion_state::ticked;
use mcrs_minecraft_entity_visual::MIN_FOLLOW_DISTANCE_SQUARED;
use mcrs_minecraft_entity_visual::ORB_STEPS;
use mcrs_minecraft_motion_state::Age;

#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct OrbTarget {
    target: DVec3,
    last: DVec3,
    remaining_steps: u8,
}

impl OrbTarget {
    #[must_use]
    pub fn is_active(&self) -> bool {
        self.remaining_steps > 0
    }

    #[must_use]
    pub fn reference(&self, current: DVec3) -> DVec3 {
        if self.is_active() {
            self.target
        } else {
            current
        }
    }

    pub fn start(&mut self, current: DVec3, target: DVec3) {
        self.target = target;
        self.remaining_steps = ORB_STEPS;
        self.last = current;
    }

    #[must_use]
    pub fn step(&mut self, current: DVec3) -> DVec3 {
        if !self.is_active() {
            return current;
        }
        let moved = current - self.last;
        if moved.length_squared() > MIN_FOLLOW_DISTANCE_SQUARED {
            self.target += moved;
        }
        let fraction = 1.0 / f64::from(self.remaining_steps);
        let next = current.lerp(self.target, fraction);
        self.remaining_steps = self.remaining_steps.saturating_sub(1);
        self.last = next;
        next
    }
}

pub(crate) fn step_orb_targets(
    mut orbs: Populated<(Ref<Age>, &mut Transform, &mut OrbTarget), Without<Player>>,
) {
    for (age, transform, mut orb) in &mut orbs {
        if !ticked(&age) || !orb.is_active() {
            continue;
        }
        let next = orb.step(transform.translation);
        transform
            .map_unchanged(|transform| &mut transform.translation)
            .set_if_neq(next);
    }
}
