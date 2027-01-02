use mcrs_minecraft_mob_effect_key::mob_effect_keys::MobEffect;

use crate::OrientationState;

const INPUT_DECAY: f32 = 0.98;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MoveInput {
    pub sideways: f32,
    pub vertical: f32,
    pub forward: f32,
}

const STILL_INPUT: f64 = 1.0e-7;

#[derive(Clone, Copy, Debug, Default)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
pub struct Steering {
    pub input: MoveInput,
    pub jump: bool,
    pub speed: f32,
    pub wanted: WantedRotation,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WantedRotation {
    pub yaw: f32,
    pub pitch: f32,
    pub head_yaw: f32,
}

impl From<OrientationState> for WantedRotation {
    fn from(orientation: OrientationState) -> Self {
        Self {
            yaw: orientation.yaw,
            pitch: orientation.pitch,
            head_yaw: orientation.head_yaw,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TravelState {
    #[default]
    Open,
    Closed,
}

impl Steering {
    #[must_use]
    pub fn is_still(&self) -> bool {
        self.input.length_squared() < STILL_INPUT && !self.jump
    }

    pub fn decay(&mut self) {
        self.input.sideways *= INPUT_DECAY;
        self.input.forward *= INPUT_DECAY;
    }

    fn float_bits(&self) -> [u32; 7] {
        let Self {
            input:
                MoveInput {
                    sideways,
                    vertical,
                    forward,
                },
            jump: _,
            speed,
            wanted:
                WantedRotation {
                    yaw,
                    pitch,
                    head_yaw,
                },
        } = *self;
        [sideways, vertical, forward, speed, yaw, pitch, head_yaw].map(f32::to_bits)
    }
}

impl PartialEq for Steering {
    fn eq(&self, other: &Self) -> bool {
        self.jump == other.jump && self.float_bits() == other.float_bits()
    }
}

impl MoveInput {
    #[must_use]
    pub(crate) fn length_squared(&self) -> f64 {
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

impl MotionEffects {
    #[must_use]
    pub fn of(amplifiers: impl IntoIterator<Item = (MobEffect, u8)>) -> Self {
        let mut effects = Self::default();
        for (effect, amplifier) in amplifiers {
            match effect {
                MobEffect::SlowFalling => effects.slow_falling = true,
                MobEffect::Levitation => effects.levitation = Some(amplifier),
                MobEffect::JumpBoost => effects.jump_boost = Some(amplifier),
                MobEffect::Weaving => effects.weaving = true,
                MobEffect::Blindness => effects.blindness = true,
                _ => {}
            }
        }
        effects
    }
}
