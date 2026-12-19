use bevy_ecs::component::Component;
use glam::DVec3;
use mcrs_minecraft_trig::wrap_degrees_f64;

const STEPS: u8 = 3;
const MIN_FOLLOW_DISTANCE_SQUARED: f64 = 1e-5;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct OrbPlacement {
    pub position: DVec3,
    pub yaw: f32,
    pub pitch: f32,
}

#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct OrbTarget {
    target: OrbPlacement,
    remaining_steps: u8,
    last: OrbPlacement,
}

impl OrbTarget {
    #[must_use]
    pub fn is_active(&self) -> bool {
        self.remaining_steps > 0
    }

    #[must_use]
    pub fn reference(&self, current: OrbPlacement) -> OrbPlacement {
        if self.is_active() {
            self.target
        } else {
            current
        }
    }

    pub fn start(&mut self, current: OrbPlacement, target: OrbPlacement) {
        if self.is_active() && self.target == target {
            return;
        }
        self.target = target;
        self.remaining_steps = STEPS;
        self.last = current;
    }

    #[must_use]
    pub fn step(&mut self, current: OrbPlacement) -> OrbPlacement {
        if !self.is_active() {
            return current;
        }
        let moved = current.position - self.last.position;
        if moved.length_squared() > MIN_FOLLOW_DISTANCE_SQUARED {
            self.target.position += moved;
        }
        self.target.yaw += current.yaw - self.last.yaw;
        self.target.pitch += current.pitch - self.last.pitch;
        let fraction = 1.0 / f64::from(self.remaining_steps);
        let (yaw, pitch) = (f64::from(current.yaw), f64::from(current.pitch));
        let yaw = (yaw + fraction * wrap_degrees_f64(f64::from(self.target.yaw) - yaw)) as f32;
        let pitch = (pitch + fraction * (f64::from(self.target.pitch) - pitch)) as f32;
        let next = OrbPlacement {
            position: current.position.lerp(self.target.position, fraction),
            yaw: yaw % 360.0,
            pitch: (pitch % 360.0).clamp(-90.0, 90.0),
        };
        self.remaining_steps = self.remaining_steps.saturating_sub(1);
        self.last = next;
        next
    }
}
