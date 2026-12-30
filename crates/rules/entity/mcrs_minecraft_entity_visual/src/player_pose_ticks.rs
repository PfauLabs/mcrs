use mcrs_minecraft_entity_value::FallFlying;
use mcrs_minecraft_numeric::Ticked;
use mcrs_minecraft_pose::Pose;

const SWIM_AMOUNT_STEP: f32 = 0.09;

#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PlayerPoseTicks {
    pub swim_amount: Ticked<f32>,
    pub fall_flying_ticks: u32,
}

impl PlayerPoseTicks {
    pub fn advance(&mut self, pose: Pose, fall_flying: FallFlying) {
        let current = self.swim_amount.current;
        self.swim_amount.advance(if pose == Pose::Swimming {
            (current + SWIM_AMOUNT_STEP).min(1.0)
        } else {
            (current - SWIM_AMOUNT_STEP).max(0.0)
        });
        self.fall_flying_ticks = if fall_flying.0 {
            self.fall_flying_ticks.saturating_add(1)
        } else {
            0
        };
    }

    #[must_use]
    pub fn frame_swim_amount(&self, partial_tick: f32) -> f32 {
        self.swim_amount.at(partial_tick)
    }
}
