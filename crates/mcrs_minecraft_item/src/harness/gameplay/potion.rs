use crate::component::PotionContents;
use crate::component::common::{MobEffectDetails, MobEffectInstance};
use crate::harness::{Sample, entry};
use mcrs_minecraft_nbt::{COMPOUND_ID, INT_ID, LIST_ID, STRING_ID};

impl Sample for PotionContents {
    fn nbt_tags(&self) -> Vec<(&'static str, u8)> {
        let mut tags = vec![("", COMPOUND_ID)];
        if self.potion.is_some() {
            tags.push(("potion", STRING_ID));
        }
        if self.custom_color.is_some() {
            tags.push(("custom_color", INT_ID));
        }
        if !self.custom_effects.is_empty() {
            tags.push(("custom_effects", LIST_ID));
        }
        if self.custom_name.is_some() {
            tags.push(("custom_name", STRING_ID));
        }
        tags
    }

    fn samples() -> Vec<Self> {
        let effect = |path: &str, details: MobEffectDetails| MobEffectInstance {
            id: entry(path),
            details,
        };
        vec![
            PotionContents::default(),
            PotionContents::potion(entry("swiftness")),
            PotionContents {
                custom_color: Some(-13083194),
                ..PotionContents::default()
            },
            PotionContents {
                potion: Some(entry("water")),
                custom_color: Some(0xFF0000),
                custom_effects: vec![
                    effect(
                        "speed",
                        MobEffectDetails {
                            amplifier: 1,
                            duration: 100,
                            ..MobEffectDetails::default()
                        },
                    ),
                    effect(
                        "haste",
                        MobEffectDetails {
                            duration: -1,
                            ambient: true,
                            show_particles: false,
                            show_icon: true,
                            ..MobEffectDetails::default()
                        },
                    ),
                ],
                custom_name: Some("mcrs".into()),
            },
        ]
    }
}
