use std::io::Write;

use glam::DVec3;
use mcrs_minecraft_wire::{Decode, Encode, Result};

#[derive(Copy, Clone, PartialEq, Default, Debug, Encode, Decode)]
pub struct Look {
    pub yaw: f32,
    pub pitch: f32,
}

bitflags::bitflags! {
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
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
    }
}

impl RelativeFlags {
    #[must_use]
    pub fn resolve_position(self, kept: DVec3, sent: DVec3) -> DVec3 {
        self.resolve([Self::X, Self::Y, Self::Z], kept, sent)
    }

    #[must_use]
    pub fn resolve_velocity(self, kept: DVec3, sent: DVec3) -> DVec3 {
        self.resolve(
            [Self::VELOCITY_X, Self::VELOCITY_Y, Self::VELOCITY_Z],
            kept,
            sent,
        )
    }

    #[must_use]
    pub fn resolve_look(self, kept: Look, sent: Look) -> Look {
        let angle = |flag, kept: f32, sent: f32| {
            if self.contains(flag) {
                kept + sent
            } else {
                sent
            }
        };
        Look {
            yaw: angle(Self::YAW, kept.yaw, sent.yaw),
            pitch: angle(Self::PITCH, kept.pitch, sent.pitch).clamp(-90.0, 90.0),
        }
    }

    fn resolve(self, axes: [Self; 3], kept: DVec3, sent: DVec3) -> DVec3 {
        let relative = axes.map(|axis| self.contains(axis));
        DVec3::select(relative.into(), kept + sent, sent)
    }
}

impl Encode for RelativeFlags {
    fn encode(&self, w: impl Write) -> Result<()> {
        self.bits().encode(w)
    }
}

impl Decode<'_> for RelativeFlags {
    fn decode(r: &mut &[u8]) -> Result<Self> {
        Ok(Self::from_bits_truncate(i32::decode(r)?))
    }
}
