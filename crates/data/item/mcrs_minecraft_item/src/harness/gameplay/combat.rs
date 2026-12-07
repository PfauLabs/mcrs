use crate::component::combat::{is_default_reductions, is_ten};
use crate::component::{
    BlocksAttacks, DamageReduction, ItemDamageFunction, KineticCondition, KineticWeapon,
    PiercingWeapon, is_zero,
};
use crate::harness::{Sample, entry, list_set, one_set, tag_set};
use mcrs_minecraft_registries::{Ref, Resolved};
use mcrs_minecraft_resource::rl;
use mcrs_minecraft_sound::{Sound, SoundEventValue, SoundRange};
use std::sync::Arc;

impl Sample for BlocksAttacks {
    fn nbt_tags(&self) -> Vec<(&'static str, u8)> {
        use mcrs_minecraft_nbt::{COMPOUND_ID, FLOAT_ID, LIST_ID, STRING_ID};
        let mut tags = vec![("", COMPOUND_ID)];
        if !is_zero(&self.block_delay_seconds) {
            tags.push(("block_delay_seconds", FLOAT_ID));
        }
        if !is_default_reductions(&self.damage_reductions) {
            tags.push(("damage_reductions", LIST_ID));
        }
        if !self.item_damage.is_default() {
            tags.extend([
                ("item_damage", COMPOUND_ID),
                ("item_damage.threshold", FLOAT_ID),
            ]);
        }
        if self.bypassed_by.is_some() {
            tags.push(("bypassed_by", STRING_ID));
        }
        tags
    }

    fn samples() -> Vec<Self> {
        vec![
            BlocksAttacks::default(),
            BlocksAttacks {
                block_delay_seconds: 0.25,
                disable_cooldown_scale: 2.0,
                damage_reductions: vec![
                    DamageReduction {
                        horizontal_blocking_angle: 45.0,
                        types: Some(tag_set("bypasses_shield")),
                        base: 1.0,
                        factor: 0.5,
                    },
                    DamageReduction {
                        types: Some(list_set(&["in_fire", "lava"])),
                        ..Default::default()
                    },
                    DamageReduction {
                        types: Some(one_set("lava")),
                        base: 2.0,
                        factor: 0.0,
                        ..Default::default()
                    },
                ],
                item_damage: ItemDamageFunction {
                    threshold: 3.0,
                    base: 1.0,
                    factor: 0.25,
                },
                bypassed_by: Some(one_set("in_fire")),
                block_sound: Some(item_break()),
                disable_sound: Some(Ref::Inline(Arc::new(SoundEventValue {
                    sound_id: rl!("mcrs:off").to_buf(),
                    range: SoundRange(None),
                }))),
            },
        ]
    }
}

impl Sample for PiercingWeapon {
    fn nbt_tags(&self) -> Vec<(&'static str, u8)> {
        let mut tags = vec![("", mcrs_minecraft_nbt::COMPOUND_ID)];
        if self.dismounts {
            tags.push(("dismounts", mcrs_minecraft_nbt::BYTE_ID));
        }
        tags
    }

    fn samples() -> Vec<Self> {
        vec![
            PiercingWeapon::default(),
            PiercingWeapon {
                deals_knockback: false,
                dismounts: true,
                sound: Some(item_break()),
                hit_sound: Some(Ref::Inline(Arc::new(SoundEventValue {
                    sound_id: rl!("mcrs:hit").to_buf(),
                    range: SoundRange(Some(4.0)),
                }))),
            },
        ]
    }
}

impl Sample for KineticWeapon {
    fn nbt_tags(&self) -> Vec<(&'static str, u8)> {
        use mcrs_minecraft_nbt::{COMPOUND_ID, FLOAT_ID, INT_ID};
        let mut tags = vec![("", COMPOUND_ID)];
        if !is_ten(&self.contact_cooldown_ticks) {
            tags.push(("contact_cooldown_ticks", INT_ID));
        }
        if self.damage_conditions.is_some() {
            tags.extend([
                ("damage_conditions", COMPOUND_ID),
                ("damage_conditions.max_duration_ticks", INT_ID),
                ("damage_conditions.min_speed", FLOAT_ID),
            ]);
        }
        tags
    }

    fn samples() -> Vec<Self> {
        vec![
            KineticWeapon::default(),
            KineticWeapon {
                contact_cooldown_ticks: mcrs_minecraft_codec::Bounded(5),
                delay_ticks: mcrs_minecraft_codec::Bounded(2),
                dismount_conditions: Some(KineticCondition {
                    max_duration_ticks: mcrs_minecraft_codec::Bounded(10),
                    min_speed: 0.0,
                    min_relative_speed: 0.0,
                }),
                knockback_conditions: Some(KineticCondition {
                    max_duration_ticks: mcrs_minecraft_codec::Bounded(20),
                    min_speed: 1.5,
                    min_relative_speed: 0.0,
                }),
                damage_conditions: Some(KineticCondition {
                    max_duration_ticks: mcrs_minecraft_codec::Bounded(30),
                    min_speed: 0.5,
                    min_relative_speed: 2.0,
                }),
                forward_movement: 0.5,
                damage_multiplier: 2.0,
                sound: Some(item_break()),
                hit_sound: Some(Ref::Id(entry("item.armor.equip_generic"))),
            },
        ]
    }
}

fn item_break() -> Sound<Resolved> {
    Ref::Id(entry("entity.item.break"))
}
