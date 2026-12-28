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

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Teleported {
    pub position: DVec3,
    pub velocity: DVec3,
    pub look: Look,
}

#[must_use]
pub fn teleported(position: DVec3, velocity: DVec3, look: Look, packet: &Teleport) -> Teleported {
    let mut body = BodyState {
        position,
        velocity,
        ..BodyState::default()
    };
    let mut rotation = OrientationState::facing(look.yaw, look.pitch);
    apply_teleport(&mut body, &mut rotation, packet);
    Teleported {
        position: body.position,
        velocity: body.velocity,
        look: Look {
            yaw: rotation.yaw,
            pitch: rotation.pitch,
        },
    }
}

fn radians(degrees: f32) -> f64 {
    f64::from((f64::from(degrees) * RADIANS_PER_DEGREE) as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn teleport(flags: &[RelativeFlags], look: Look, velocity: DVec3) -> Teleport {
        Teleport {
            position: DVec3::new(1.0, 2.0, 3.0),
            velocity,
            yaw: look.yaw,
            pitch: look.pitch,
            relative: flags.iter().copied().collect(),
        }
    }

    fn landing(teleport: &Teleport) -> (DVec3, OrientationState, DVec3) {
        let mut rotation = OrientationState::facing(45.0, 10.0);
        let mut body = BodyState {
            position: DVec3::new(10.0, 64.0, -5.0),
            velocity: DVec3::new(1.0, 0.0, -1.0),
            ..BodyState::default()
        };
        apply_teleport(&mut body, &mut rotation, teleport);
        (body.position, rotation, body.velocity)
    }

    #[test]
    fn each_relative_flag_adds_to_its_own_component() {
        let look = Look {
            yaw: 90.0,
            pitch: -5.0,
        };
        let change = DVec3::new(0.5, 1.0, -0.5);
        let (position, rotation, velocity) = landing(&teleport(&[], look, change));
        assert_eq!(position, DVec3::new(1.0, 2.0, 3.0));
        assert_eq!((rotation.yaw, rotation.pitch), (90.0, -5.0));
        assert_eq!(velocity, change);

        let cases = [
            (RelativeFlags::X, DVec3::new(11.0, 2.0, 3.0)),
            (RelativeFlags::Y, DVec3::new(1.0, 66.0, 3.0)),
            (RelativeFlags::Z, DVec3::new(1.0, 2.0, -2.0)),
        ];
        for (flag, expected) in cases {
            let (position, ..) = landing(&teleport(&[flag], look, change));
            assert_eq!(position, expected, "{flag:?}");
        }
        let (_, rotation, _) = landing(&teleport(&[RelativeFlags::YAW], look, change));
        assert_eq!((rotation.yaw, rotation.pitch), (135.0, -5.0));
        let (_, rotation, _) = landing(&teleport(&[RelativeFlags::PITCH], look, change));
        assert_eq!((rotation.yaw, rotation.pitch), (90.0, 5.0));
        let cases = [
            (RelativeFlags::VELOCITY_X, DVec3::new(1.5, 1.0, -0.5)),
            (RelativeFlags::VELOCITY_Y, DVec3::new(0.5, 1.0, -0.5)),
            (RelativeFlags::VELOCITY_Z, DVec3::new(0.5, 1.0, -1.5)),
        ];
        for (flag, expected) in cases {
            let (.., velocity) = landing(&teleport(&[flag], look, change));
            assert_eq!(velocity, expected, "{flag:?}");
        }
    }

    #[test]
    fn rotate_delta_turns_the_velocity_with_the_yaw_change() {
        let flags = [
            RelativeFlags::YAW,
            RelativeFlags::PITCH,
            RelativeFlags::ROTATE_VELOCITY,
            RelativeFlags::VELOCITY_X,
            RelativeFlags::VELOCITY_Y,
            RelativeFlags::VELOCITY_Z,
        ];
        let look = Look {
            yaw: 90.0,
            pitch: 0.0,
        };
        let (.., velocity) = landing(&teleport(&flags, look, DVec3::ZERO));
        assert!(
            velocity.abs_diff_eq(DVec3::new(1.0, 0.0, 1.0), 1e-6),
            "{velocity:?}"
        );
    }
}
