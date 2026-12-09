use crate::component::common::RgbInt;
use crate::component::{
    AttackRange, BlockState, CustomModelData, Food, TooltipDisplay, UseCooldown, UseEffects, Weapon,
};
use crate::harness::Sample;
use mcrs_minecraft_codec::Bounded;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_key::item_keys::Item;
use mcrs_minecraft_nbt::{BYTE_ID, COMPOUND_ID, FLOAT_ID, INT_ID, LIST_ID, STRING_ID};
use std::collections::BTreeMap;

impl Sample for UseEffects {
    fn nbt_tags(&self) -> Vec<(&'static str, u8)> {
        let mut tags = vec![("", COMPOUND_ID)];
        if self.can_sprint {
            tags.extend([
                ("can_sprint", BYTE_ID),
                ("interact_vibrations", BYTE_ID),
                ("speed_multiplier", FLOAT_ID),
            ]);
        }
        tags
    }

    fn samples() -> Vec<Self> {
        vec![
            UseEffects::default(),
            UseEffects {
                can_sprint: true,
                interact_vibrations: false,
                speed_multiplier: 0.5,
            },
        ]
    }
}

impl Sample for CustomModelData {
    fn nbt_tags(&self) -> Vec<(&'static str, u8)> {
        let mut tags = vec![("", COMPOUND_ID)];
        if !self.floats.is_empty() {
            tags.extend([
                ("floats", LIST_ID),
                ("flags", LIST_ID),
                ("strings", LIST_ID),
                ("colors", LIST_ID),
            ]);
        }
        tags
    }

    fn samples() -> Vec<Self> {
        vec![
            CustomModelData::default(),
            CustomModelData {
                floats: vec![1.5, -2.0],
                flags: vec![true, false],
                strings: vec!["a".into(), "b".into()],
                colors: vec![RgbInt(0xFF0000), RgbInt(-16711936)],
            },
        ]
    }
}

impl Sample for TooltipDisplay {
    fn nbt_tags(&self) -> Vec<(&'static str, u8)> {
        let mut tags = vec![("", COMPOUND_ID)];
        if self.hide_tooltip {
            tags.extend([("hide_tooltip", BYTE_ID), ("hidden_components", LIST_ID)]);
        }
        tags
    }

    fn samples() -> Vec<Self> {
        vec![
            TooltipDisplay::default(),
            TooltipDisplay::new(
                true,
                vec![
                    DataComponentType::Enchantments,
                    DataComponentType::Lore,
                    DataComponentType::CreativeSlotLock,
                ],
            ),
        ]
    }
}

impl Sample for Food {
    fn nbt_tags(&self) -> Vec<(&'static str, u8)> {
        let mut tags = vec![
            ("", COMPOUND_ID),
            ("nutrition", INT_ID),
            ("saturation", FLOAT_ID),
        ];
        if self.can_always_eat {
            tags.push(("can_always_eat", BYTE_ID));
        }
        tags
    }

    fn samples() -> Vec<Self> {
        vec![
            Food {
                nutrition: Bounded(4),
                saturation: 2.4,
                can_always_eat: false,
            },
            Food {
                nutrition: Bounded(1),
                saturation: 0.6,
                can_always_eat: true,
            },
        ]
    }
}

impl Sample for UseCooldown {
    fn nbt_tags(&self) -> Vec<(&'static str, u8)> {
        let mut tags = vec![("", COMPOUND_ID), ("seconds", FLOAT_ID)];
        if self.cooldown_group.is_some() {
            tags.push(("cooldown_group", STRING_ID));
        }
        tags
    }

    fn samples() -> Vec<Self> {
        vec![
            UseCooldown {
                seconds: 1.5,
                cooldown_group: None,
            },
            UseCooldown {
                seconds: 0.5,
                cooldown_group: Some(Item::EnderPearl.location().to_buf()),
            },
        ]
    }
}

impl Sample for Weapon {
    fn nbt_tags(&self) -> Vec<(&'static str, u8)> {
        let mut tags = vec![("", COMPOUND_ID)];
        if *self != Weapon::default() {
            tags.extend([
                ("item_damage_per_attack", INT_ID),
                ("disable_blocking_for_seconds", FLOAT_ID),
            ]);
        }
        tags
    }

    fn samples() -> Vec<Self> {
        vec![
            Weapon::default(),
            Weapon {
                item_damage_per_attack: Bounded(2),
                disable_blocking_for_seconds: 5.0,
            },
        ]
    }
}

impl Sample for AttackRange {
    fn nbt_tags(&self) -> Vec<(&'static str, u8)> {
        let mut tags = vec![("", COMPOUND_ID)];
        if *self != AttackRange::default() {
            tags.extend([
                ("min_reach", FLOAT_ID),
                ("max_reach", FLOAT_ID),
                ("min_creative_reach", FLOAT_ID),
                ("max_creative_reach", FLOAT_ID),
                ("hitbox_margin", FLOAT_ID),
                ("mob_factor", FLOAT_ID),
            ]);
        }
        tags
    }

    fn samples() -> Vec<Self> {
        vec![
            AttackRange::default(),
            AttackRange {
                min_reach: 1.0,
                max_reach: 4.0,
                min_creative_reach: 0.5,
                max_creative_reach: 6.0,
                hitbox_margin: 0.1,
                mob_factor: 1.5,
            },
        ]
    }
}

impl Sample for BlockState {
    fn nbt_tags(&self) -> Vec<(&'static str, u8)> {
        let mut tags = vec![("", COMPOUND_ID)];
        if !self.0.is_empty() {
            tags.push(("facing", STRING_ID));
        }
        tags
    }

    fn samples() -> Vec<Self> {
        vec![
            BlockState::default(),
            BlockState(BTreeMap::from([
                ("facing".to_string(), "north".to_string()),
                ("lit".to_string(), "true".to_string()),
            ])),
        ]
    }
}
