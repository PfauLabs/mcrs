use crate::{MotionAttributes, MotionRow, Orientation};

pub const CORPSE_REMOVAL_TICKS: u8 = 20;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Living {
    pub attributes: MotionAttributes,
    pub effects: MotionEffects,
    pub input: MoveInput,
    pub jump: bool,
    pub speed: f32,
    pub jump_delay: u8,
    pub orientation: Orientation,
    pub travel: Travel,
    pub in_powder_snow: bool,
    pub walks_on_powder_snow: bool,
    pub steering: Option<Steering>,
}

const _: () = assert!(
    size_of::<Living>() == 160,
    "a mob row pays nothing for its attribute instances: they live in a side table"
);

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MoveInput {
    pub sideways: f32,
    pub vertical: f32,
    pub forward: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Steering {
    pub input: MoveInput,
    pub jump: bool,
    pub speed: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Travel {
    #[default]
    Open,
    Closed,
}

impl Living {
    #[must_use]
    pub fn of(row: &MotionRow) -> Self {
        let mut living = Self::default();
        living.attributes.step_height = row.step_height;
        living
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
    pub dolphins_grace: bool,
}
