use std::fmt;

use mcrs_minecraft_wire::{Decode, Encode};

const STEPS_PER_TURN: f32 = 256.0;

#[derive(Copy, Clone, PartialEq, Eq, Default, Encode, Decode)]
pub struct ByteAngle(pub u8);

impl ByteAngle {
    #[must_use]
    pub fn from_degrees(degrees: f32) -> Self {
        let steps = (degrees / 360.0 * STEPS_PER_TURN).floor() as i32;
        Self(steps as u8)
    }

    #[must_use]
    pub fn to_degrees(self) -> f32 {
        f32::from(self.0.cast_signed()) * (360.0 / STEPS_PER_TURN)
    }
}

impl fmt::Display for ByteAngle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}°", self.to_degrees())
    }
}

impl fmt::Debug for ByteAngle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}
