use mcrs_minecraft_core::Look;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rotation(Look);

impl Rotation {
    pub(crate) const ZERO: Self = Self(Look {
        yaw: 0.0,
        pitch: 0.0,
    });

    #[inline]
    pub fn new(yaw: f32, pitch: f32) -> Self {
        Self::ZERO.store(Look { yaw, pitch })
    }

    #[inline]
    #[must_use]
    pub fn store(self, look: Look) -> Self {
        Self(look.finite_or(self.0).remainder_pitch().limit_pitch())
    }

    #[inline]
    pub fn from_look(look: Look) -> Self {
        Self(look.limit_pitch())
    }

    #[inline]
    pub const fn yaw(self) -> f32 {
        self.0.yaw
    }

    #[inline]
    pub const fn pitch(self) -> f32 {
        self.0.pitch
    }

    #[inline]
    #[must_use]
    pub fn turn(self, yaw: f32, pitch: f32) -> Self {
        Self::from_look(Look {
            yaw: self.0.yaw + yaw,
            pitch: self.0.pitch + pitch,
        })
    }
}

impl From<Rotation> for Look {
    fn from(rotation: Rotation) -> Self {
        rotation.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;
    use std::path::Path;

    #[derive(Deserialize)]
    struct Recording {
        player_load: Vec<Load>,
    }

    #[derive(Deserialize)]
    struct Load {
        saved: [String; 2],
        player_position: Sent,
    }

    #[derive(Deserialize)]
    struct Sent {
        yaw: Angle,
        pitch: Angle,
    }

    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Angle {
        Degrees(f32),
        Held(String),
    }

    impl Angle {
        fn or(&self, held: f32) -> f32 {
            match self {
                Self::Degrees(degrees) => *degrees,
                Self::Held(source) => {
                    assert_eq!(source, "random", "the saved angle is not finite");
                    held
                }
            }
        }
    }

    #[test]
    fn a_store_gives_the_recorded_rotation_of_each_saved_one() {
        let file = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../../docs/spec/fixtures/entity-rotation.json");
        let recording: Recording =
            serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap();
        let held = Rotation::new(12.5, 0.0);
        for Load {
            saved,
            player_position,
        } in recording.player_load
        {
            let [yaw, pitch] = saved.each_ref().map(|angle| angle.parse().unwrap());
            assert_eq!(
                Look::from(held.store(Look { yaw, pitch })),
                Look {
                    yaw: player_position.yaw.or(held.yaw()),
                    pitch: player_position.pitch.or(held.pitch()),
                },
                "PHY-ROT-003: {saved:?}"
            );
        }
    }

    #[test]
    fn a_store_takes_the_remainder_of_the_pitch_and_a_teleport_only_clamps_it() {
        for (pitch, stored, teleported) in [
            (400.0, 40.0, 90.0),
            (-400.0, -40.0, -90.0),
            (300.0, 90.0, 90.0),
            (120.0, 90.0, 90.0),
            (8.099984, 8.099984, 8.099984),
        ] {
            let look = Look { yaw: 720.0, pitch };
            assert_eq!(
                [Rotation::ZERO.store(look), Rotation::from_look(look)].map(Look::from),
                [stored, teleported].map(|pitch| Look { yaw: 720.0, pitch }),
                "PHY-ROT-003, PHY-ROT-004: {pitch}"
            );
        }
    }

    #[test]
    fn a_turn_clamps_the_sum_and_keeps_the_raw_yaw() {
        let rotation = Rotation::new(720.0, 0.0).turn(-0.5, 500.0);
        assert_eq!(rotation, Rotation::new(719.5, 90.0));
    }
}
