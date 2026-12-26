use core::mem;

use mcrs_minecraft_mob_view::LookIntent;
use mcrs_voxel::BlockPos;

use crate::ControlInput;
use crate::ControlOutput;
use crate::ControlSteering;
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
    ) -> ControlOutput {
        let followed = walk.step(navigation, input, has_floatable_fluid, floor_level);
        if let Some(wanted) = followed.wanted {
            self.movement.set_wanted(wanted);
        }
        let moved = self.movement.step(input);
        let yaw = moved.yaw.unwrap_or(input.rotations.yaw);
        let head = self.look.step(
            input,
            defaults,
            input.rotations.head_yaw,
            walk.path().is_some(),
        );
        ControlOutput {
            steering: Some(ControlSteering {
                sideways: input.sideways,
                vertical: 0.0,
                forward: moved.forward,
                jump: mem::take(&mut self.jump) || moved.jump,
                speed: moved.speed.unwrap_or(input.speed),
            }),
            yaw: moved.yaw.map(|_| yaw),
            pitch: Some(head.pitch),
            head_yaw: Some(head.head_yaw),
            body_yaw: None,
        }
    }
}
