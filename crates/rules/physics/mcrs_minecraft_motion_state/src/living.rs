pub const CORPSE_REMOVAL_TICKS: u8 = 20;
use crate::OrientationState;

const INPUT_DECAY: f32 = 0.98;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MoveInput {
    pub sideways: f32,
    pub vertical: f32,
    pub forward: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
pub struct Steering {
    pub input: MoveInput,
    pub jump: bool,
    pub speed: f32,
    pub wanted: OrientationState,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TravelState {
    #[default]
    Open,
    Closed,
}

impl Steering {
    pub fn decay(&mut self) {
        self.input.sideways *= INPUT_DECAY;
        self.input.forward *= INPUT_DECAY;
    }
}

impl MoveInput {
    #[must_use]
    pub fn length_squared(&self) -> f64 {
        let [x, y, z] = [self.sideways, self.vertical, self.forward].map(f64::from);
        x * x + y * y + z * z
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct MotionEffects {
    pub slow_falling: bool,
    pub levitation: Option<u8>,
    pub jump_boost: Option<u8>,
    pub weaving: bool,
    pub blindness: bool,
}
