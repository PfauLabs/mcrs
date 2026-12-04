use crate::component::{FireworkExplosion, FireworkShape, Fireworks};
use crate::harness::Sample;
use mcrs_minecraft_core::Bounded;
use mcrs_minecraft_nbt::{BYTE_ID, COMPOUND_ID, LIST_ID, STRING_ID};

impl Sample for FireworkExplosion {
    fn nbt_tags(&self) -> Vec<(&'static str, u8)> {
        let mut tags = vec![("", COMPOUND_ID), ("shape", STRING_ID)];
        if self.has_trail {
            tags.extend([
                ("colors", LIST_ID),
                ("fade_colors", LIST_ID),
                ("has_trail", BYTE_ID),
                ("has_twinkle", BYTE_ID),
            ]);
        }
        tags
    }

    fn samples() -> Vec<Self> {
        vec![
            FireworkExplosion::default(),
            FireworkExplosion {
                shape: FireworkShape::Star,
                colors: vec![0xFF0000, 0x00FF00],
                fade_colors: vec![0x0000FF],
                has_trail: true,
                has_twinkle: true,
            },
        ]
    }
}

impl Sample for Fireworks {
    fn nbt_tags(&self) -> Vec<(&'static str, u8)> {
        let mut tags = vec![("", COMPOUND_ID)];
        if self.flight_duration != 0 {
            tags.extend([("flight_duration", BYTE_ID), ("explosions", LIST_ID)]);
        }
        tags
    }

    fn samples() -> Vec<Self> {
        vec![
            Fireworks::default(),
            Fireworks {
                flight_duration: 200,
                explosions: Bounded(vec![FireworkExplosion {
                    shape: FireworkShape::Burst,
                    colors: vec![1],
                    ..Default::default()
                }]),
            },
        ]
    }
}
