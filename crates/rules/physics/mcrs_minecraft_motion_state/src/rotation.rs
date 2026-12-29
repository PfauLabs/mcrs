use mcrs_minecraft_core::Look;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rotation {
    yaw: f32,
    pitch: f32,
}

impl Rotation {
    pub(crate) const ZERO: Self = Self {
        yaw: 0.0,
        pitch: 0.0,
    };

    #[inline]
    pub fn new(yaw: f32, pitch: f32) -> Self {
        Self {
            yaw,
            pitch: pitch.clamp(-90.0, 90.0),
        }
    }

    #[inline]
    pub const fn yaw(self) -> f32 {
        self.yaw
    }

    #[inline]
    pub const fn pitch(self) -> f32 {
        self.pitch
    }

    #[inline]
    #[must_use]
    pub fn turn(self, yaw: f32, pitch: f32) -> Self {
        Self::new(self.yaw + yaw, self.pitch + pitch)
    }
}

impl From<Rotation> for Look {
    fn from(rotation: Rotation) -> Self {
        Self {
            yaw: rotation.yaw,
            pitch: rotation.pitch,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pitch_is_clamped_to_a_quarter_turn_each_way() {
        assert_eq!(Rotation::new(0.0, 120.0).pitch(), 90.0);
        assert_eq!(Rotation::new(0.0, -120.0).pitch(), -90.0);
        assert_eq!(Rotation::new(0.0, 8.099984).pitch(), 8.099984);
        assert_eq!(
            Rotation::ZERO.turn(0.0, 500.0).turn(0.0, 500.0).pitch(),
            90.0
        );
    }

    #[test]
    fn a_yaw_of_720_survives_a_round_trip() {
        let rotation = Rotation::new(720.0, 0.0).turn(-0.5, 0.0);
        assert_eq!(rotation.yaw(), 719.5, "PHY-NUM-005: the yaw is raw");
        let look: Look = rotation.into();
        assert_eq!(Rotation::new(look.yaw, look.pitch), rotation);
    }
}
