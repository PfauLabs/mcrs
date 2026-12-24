use glam::DVec3;
use mcrs_minecraft_core::{Look, RelativeFlags};
use mcrs_minecraft_trig::Sine;

use mcrs_minecraft_motion_state::BodyState;
use mcrs_minecraft_motion_state::OrientationState;

const RADIANS_PER_DEGREE: f64 = 0.017453292519943295;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Teleport {
    pub position: DVec3,
    pub velocity: DVec3,
    pub yaw: f32,
    pub pitch: f32,
    pub relative: RelativeFlags,
}

pub fn apply_teleport(body: &mut BodyState, rotation: &mut OrientationState, packet: &Teleport) {
    let relative = packet.relative;
    let position = relative.resolve_position(body.position, packet.position);
    let Look { yaw, pitch } = relative.resolve_look(
        Look {
            yaw: rotation.yaw,
            pitch: rotation.pitch,
        },
        Look {
            yaw: packet.yaw,
            pitch: packet.pitch,
        },
    );
    let mut velocity = body.velocity;
    if relative.contains(RelativeFlags::ROTATE_VELOCITY) {
        let about_x = radians(rotation.pitch - pitch);
        let (cos, sin) = (
            f64::from(Sine::Nearest.cos(about_x)),
            f64::from(Sine::Nearest.sin(about_x)),
        );
        velocity = DVec3::new(
            velocity.x,
            velocity.y * cos + velocity.z * sin,
            velocity.z * cos - velocity.y * sin,
        );
        let about_y = radians(rotation.yaw - yaw);
        let (cos, sin) = (
            f64::from(Sine::Nearest.cos(about_y)),
            f64::from(Sine::Nearest.sin(about_y)),
        );
        velocity = DVec3::new(
            velocity.x * cos + velocity.z * sin,
            velocity.y,
            velocity.z * cos - velocity.x * sin,
        );
    }
    body.velocity = relative.resolve_velocity(velocity, packet.velocity);
    body.position = position;
    rotation.yaw = yaw;
    rotation.pitch = pitch;
}

fn radians(degrees: f32) -> f64 {
    f64::from((f64::from(degrees) * RADIANS_PER_DEGREE) as f32)
}
