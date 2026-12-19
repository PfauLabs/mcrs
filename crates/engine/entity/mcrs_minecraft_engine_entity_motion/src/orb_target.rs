use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::component::Component;
use bevy_ecs::system::Populated;
use bevy_ecs::world::Ref;
use glam::DVec3;
use mcrs_minecraft_engine_entity_motion_state::MotionState;
use mcrs_minecraft_engine_entity_motion_state::ticked;
use mcrs_minecraft_motion_state::Age;

const STEPS: u8 = 3;
const MIN_FOLLOW_DISTANCE_SQUARED: f64 = 1e-5;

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
        self.remaining_steps = STEPS;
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

pub(crate) fn step_orb_targets(mut orbs: Populated<(Ref<Age>, &mut MotionState, &mut OrbTarget)>) {
    for (age, state, mut orb) in &mut orbs {
        if !ticked(&age) || !orb.is_active() {
            continue;
        }
        let next = orb.step(state.0.body.position);
        state
            .map_unchanged(|state| &mut state.0.body.position)
            .set_if_neq(next);
    }
}
