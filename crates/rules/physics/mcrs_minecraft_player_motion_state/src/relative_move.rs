use glam::{BVec3, DVec3};
use mcrs_minecraft_trig::wrap_degrees;

use crate::teleport::Teleport;
use mcrs_minecraft_core::{Look, RelativeFlags};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RelativeRotation {
    pub yaw: bool,
    pub pitch: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DimensionChange {
    Stays,
    Changes,
}

#[must_use]
pub fn relative_move(
    from_position: DVec3,
    from: Look,
    to_position: DVec3,
    to: Look,
    relative_position: BVec3,
    relative_rotation: RelativeRotation,
    dimension_change: DimensionChange,
) -> Teleport {
    let stays = dimension_change == DimensionChange::Stays;
    let mut relative = RelativeFlags::empty();
    let axes = [
        (RelativeFlags::X, RelativeFlags::VELOCITY_X),
        (RelativeFlags::Y, RelativeFlags::VELOCITY_Y),
        (RelativeFlags::Z, RelativeFlags::VELOCITY_Z),
    ];
    for ((axis, velocity), is_relative) in
        axes.into_iter().zip(<[bool; 3]>::from(relative_position))
    {
        if is_relative && stays {
            relative.insert(axis);
        }
        if is_relative {
            relative.insert(velocity);
        }
    }
    let position = DVec3::select(
        relative_position & BVec3::splat(stays),
        to_position - from_position,
        to_position,
    );
    let mut angle = |to: f32, from: f32, is_relative: bool, flag: RelativeFlags| {
        if is_relative {
            relative.insert(flag);
            wrap_degrees(to - from)
        } else {
            wrap_degrees(to)
        }
    };
    let yaw = angle(to.yaw, from.yaw, relative_rotation.yaw, RelativeFlags::YAW);
    let pitch = angle(
        to.pitch,
        from.pitch,
        relative_rotation.pitch,
        RelativeFlags::PITCH,
    );
    Teleport {
        position,
        velocity: DVec3::ZERO,
        look: Look { yaw, pitch },
        relative,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::player_state::PlayerState;
    use crate::teleport::apply_teleport;
    use mcrs_minecraft_motion_state::OrientationState;

    const AT: DVec3 = DVec3::new(0.5, 64.0, 0.5);
    const LOOK: Look = Look {
        yaw: 30.0,
        pitch: 10.0,
    };
    const ABSOLUTE: RelativeRotation = RelativeRotation {
        yaw: false,
        pitch: false,
    };
    const RELATIVE: RelativeRotation = RelativeRotation {
        yaw: true,
        pitch: true,
    };

    fn final_look(step: &Teleport) -> (f32, f32) {
        let mut state = PlayerState::new(AT);
        let mut rotation = OrientationState::facing(LOOK.yaw, LOOK.pitch);
        apply_teleport(&mut state.body, &mut rotation, step);
        (rotation.yaw, rotation.pitch)
    }

    #[test]
    fn a_move_wraps_what_it_applies_and_clamps_the_final_pitch() {
        let cases = [
            ((0.0, 270.0), ABSOLUTE, (0.0, -90.0), (0.0, -90.0)),
            ((0.0, 100.0), ABSOLUTE, (0.0, 100.0), (0.0, 90.0)),
            ((400.0, 0.0), ABSOLUTE, (40.0, 0.0), (40.0, 0.0)),
            ((30.0, 10.0), RELATIVE, (0.0, 0.0), (30.0, 10.0)),
            ((20.0, 95.0), RELATIVE, (-10.0, 85.0), (20.0, 90.0)),
        ];
        for ((yaw, pitch), relative, look, applied) in cases {
            let to = Look { yaw, pitch };
            let step = relative_move(
                AT,
                LOOK,
                AT,
                to,
                BVec3::FALSE,
                relative,
                DimensionChange::Stays,
            );
            assert_eq!((step.look.yaw, step.look.pitch), look, "{to:?}");
            assert_eq!(final_look(&step), applied, "{to:?}");
        }
    }

    #[test]
    fn a_relative_axis_carries_the_difference_and_its_two_flags() {
        let to = DVec3::new(1.5, 64.0, 3.5);
        let axes = BVec3::new(true, true, false);
        let step = relative_move(AT, LOOK, to, LOOK, axes, ABSOLUTE, DimensionChange::Stays);
        assert_eq!(step.position, DVec3::new(1.0, 0.0, 3.5));
        assert_eq!(
            step.relative,
            RelativeFlags::X
                | RelativeFlags::VELOCITY_X
                | RelativeFlags::Y
                | RelativeFlags::VELOCITY_Y
        );

        let step = relative_move(AT, LOOK, to, LOOK, axes, ABSOLUTE, DimensionChange::Changes);
        assert_eq!(step.position, to);
        assert_eq!(
            step.relative,
            RelativeFlags::VELOCITY_X | RelativeFlags::VELOCITY_Y
        );
    }
}
