use glam::{DVec2, DVec3};
use mcrs_minecraft_motion_state::OrientationState;
use mcrs_minecraft_trig::{atan2, wrap_degrees};

const TURN_SHARE: f32 = 0.2;

#[must_use]
pub fn facing(velocity: DVec3) -> OrientationState {
    let across = DVec2::new(velocity.x, velocity.z).length();
    if across == 0.0 && velocity.y == 0.0 {
        return OrientationState::default();
    }
    OrientationState {
        yaw: atan2(velocity.x, velocity.z).to_degrees() as f32,
        pitch: atan2(velocity.y, across).to_degrees() as f32,
        ..OrientationState::default()
    }
}

#[must_use]
pub fn turned(old: &OrientationState, velocity: DVec3) -> OrientationState {
    if velocity == DVec3::ZERO {
        return *old;
    }
    let target = facing(velocity);
    let turn = |old: f32, target: f32| old + TURN_SHARE * wrap_degrees(target - old);
    OrientationState {
        yaw: turn(old.yaw, target.yaw),
        pitch: turn(old.pitch, target.pitch),
        ..target
    }
}
