use mcrs_minecraft_mob_view::LookIntent;
use mcrs_minecraft_motion_state::MoveInput;
use mcrs_minecraft_motion_state::Steering;
use mcrs_minecraft_motion_state::WantedRotation;
use mcrs_voxel::BlockPos;

use crate::ControlInput;
use crate::LookDefaults;
use crate::Navigation;
use crate::PathWalk;
use crate::look_control::LookControl;
use crate::move_control::MoveControl;

#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MobControl {
    movement: MoveControl,
    look: LookControl,
    jump: bool,
}

impl MobControl {
    pub fn look(&mut self, intent: &LookIntent) {
        self.look.apply(intent);
    }

    pub fn jump(&mut self) {
        self.jump = true;
    }

    pub fn before_travel(
        &mut self,
        navigation: &mut Navigation,
        walk: &mut PathWalk,
        input: &ControlInput,
        defaults: &LookDefaults,
        has_floatable_fluid: impl Fn(BlockPos) -> bool,
        floor_level: impl Fn(BlockPos) -> Option<f64>,
    ) -> Steering {
        let followed = walk.step(navigation, input, has_floatable_fluid, floor_level);
        if let Some(wanted) = followed.wanted {
            self.movement.set_wanted(wanted);
        }
        let moved = self.movement.step(input);
        let head = self.look.step(input, defaults, walk.path().is_some());
        Steering {
            input: MoveInput {
                sideways: input.sideways,
                vertical: 0.0,
                forward: moved.forward,
            },
            jump: core::mem::take(&mut self.jump) || moved.jump,
            speed: moved.speed.unwrap_or(input.speed),
            wanted: WantedRotation {
                yaw: moved.yaw.unwrap_or(input.rotations.yaw),
                pitch: head.pitch,
                head_yaw: head.head_yaw,
            },
        }
    }
}
