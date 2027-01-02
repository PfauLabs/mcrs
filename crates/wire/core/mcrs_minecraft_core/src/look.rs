use glam::DVec3;
use mcrs_minecraft_wire::{Decode, Encode, Result, Sink};

#[derive(Copy, Clone, PartialEq, Default, Debug, Encode, Decode)]
pub struct Look {
    pub yaw: f32,
    pub pitch: f32,
}

impl Look {
    #[must_use]
    pub fn is_finite(self) -> bool {
        self.yaw.is_finite() && self.pitch.is_finite()
    }

    #[must_use]
    pub fn limit_pitch(self) -> Self {
        Self {
            pitch: self.pitch.clamp(-90.0, 90.0),
            ..self
        }
    }

    #[must_use]
    pub fn remainder_yaw(self) -> Self {
        Self {
            yaw: self.yaw % 360.0,
            ..self
        }
    }

    #[must_use]
    pub fn remainder_pitch(self) -> Self {
        Self {
            pitch: self.pitch % 360.0,
            ..self
        }
    }

    #[must_use]
    pub fn finite_or(self, held: Self) -> Self {
        let angle = |sent: f32, held| if sent.is_finite() { sent } else { held };
        Self {
            yaw: angle(self.yaw, held.yaw),
            pitch: angle(self.pitch, held.pitch),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Encode, Decode)]
pub enum LookAnchor {
    #[default]
    Feet,
    Eyes,
}

bitflags::bitflags! {
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
    pub struct RelativeFlags: i32 {
        const X = 1 << 0;
        const Y = 1 << 1;
        const Z = 1 << 2;
        const YAW = 1 << 3;
        const PITCH = 1 << 4;
        const VELOCITY_X = 1 << 5;
        const VELOCITY_Y = 1 << 6;
        const VELOCITY_Z = 1 << 7;
        const ROTATE_VELOCITY = 1 << 8;
        const POSITION = Self::X.bits() | Self::Y.bits() | Self::Z.bits();
        const ROTATION = Self::YAW.bits() | Self::PITCH.bits();
        const VELOCITY = Self::VELOCITY_X.bits() | Self::VELOCITY_Y.bits() | Self::VELOCITY_Z.bits();
    }
}

impl RelativeFlags {
    #[must_use]
    pub fn select_position(self, relative: DVec3, absolute: DVec3) -> DVec3 {
        self.select([Self::X, Self::Y, Self::Z], relative, absolute)
    }

    #[must_use]
    pub fn select_look(self, relative: Look, absolute: Look) -> Look {
        let angle = |flag, relative, absolute| {
            if self.contains(flag) {
                relative
            } else {
                absolute
            }
        };
        Look {
            yaw: angle(Self::YAW, relative.yaw, absolute.yaw),
            pitch: angle(Self::PITCH, relative.pitch, absolute.pitch),
        }
    }

    #[must_use]
    pub fn resolve_position(self, kept: DVec3, sent: DVec3) -> DVec3 {
        self.select_position(kept + sent, sent)
    }

    #[must_use]
    pub fn resolve_velocity(self, kept: DVec3, sent: DVec3) -> DVec3 {
        self.select(
            [Self::VELOCITY_X, Self::VELOCITY_Y, Self::VELOCITY_Z],
            kept + sent,
            sent,
        )
    }

    #[must_use]
    pub fn resolve_look(self, kept: Look, sent: Look) -> Look {
        let moved = Look {
            yaw: kept.yaw + sent.yaw,
            pitch: kept.pitch + sent.pitch,
        };
        self.select_look(moved, sent)
    }

    fn select(self, axes: [Self; 3], relative: DVec3, absolute: DVec3) -> DVec3 {
        let mask = axes.map(|axis| self.contains(axis));
        DVec3::select(mask.into(), relative, absolute)
    }
}

impl Encode for RelativeFlags {
    fn encode(&self, out: &mut impl Sink) -> Result<()> {
        self.bits().encode(out)
    }
}

impl Decode<'_> for RelativeFlags {
    fn decode(r: &mut &[u8]) -> Result<Self> {
        Ok(Self::from_bits_truncate(i32::decode(r)?))
    }
}
