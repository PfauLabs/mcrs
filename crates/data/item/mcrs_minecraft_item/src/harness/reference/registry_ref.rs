use crate::component::common::is_one;
use crate::component::registry_ref::is_default_mining_speed;
use crate::component::{
    BlockTransformerRef, DEFAULT_STEW_DURATION, DamageResistant, DamageTypeRef, Enchantments,
    MAX_MOB_VISIBILITY, MobVisibility, ProvidesBannerPatterns, Repairable, StewEntry,
    StoredEnchantments, SuspiciousStewEffects, Tool, ToolRule,
};
use crate::harness::{Sample, entry, list_set, one_set, tag_set};
use mcrs_minecraft_core::codec::Bounded;
use mcrs_minecraft_nbt::{COMPOUND_ID, FLOAT_ID, INT_ID, LIST_ID, STRING_ID};
use mcrs_minecraft_registries::IdSet;

impl Sample for Enchantments {
    fn nbt_tags(&self) -> Vec<(&'static str, u8)> {
        let mut tags = vec![("", COMPOUND_ID)];
        if !self.0.is_empty() {
            tags.push(("minecraft:sharpness", INT_ID));
        }
        tags
    }

    fn samples() -> Vec<Self> {
        vec![
            Enchantments::default(),
            Enchantments(vec![(entry("sharpness"), 5)]),
            Enchantments(vec![(entry("sharpness"), 1), (entry("unbreaking"), 255)]),
        ]
    }
}

impl Sample for StoredEnchantments {
    fn nbt_tags(&self) -> Vec<(&'static str, u8)> {
        self.0.nbt_tags()
    }

    fn samples() -> Vec<Self> {
        Enchantments::samples()
            .into_iter()
            .map(StoredEnchantments)
            .collect()
    }
}

impl Sample for DamageResistant {
    fn nbt_tags(&self) -> Vec<(&'static str, u8)> {
        vec![("", COMPOUND_ID), ("types", holder_set_tag(&self.types))]
    }

    fn samples() -> Vec<Self> {
        vec![
            DamageResistant {
                types: tag_set("is_fire"),
            },
            DamageResistant {
                types: one_set("lava"),
            },
            DamageResistant {
                types: list_set(&["in_fire", "lava"]),
            },
        ]
    }
}

impl Sample for Tool {
    fn nbt_tags(&self) -> Vec<(&'static str, u8)> {
        let mut tags = vec![("", COMPOUND_ID), ("rules", LIST_ID)];
        if !is_default_mining_speed(&self.default_mining_speed) {
            tags.push(("default_mining_speed", FLOAT_ID));
        }
        if !is_one(&self.damage_per_block) {
            tags.push(("damage_per_block", INT_ID));
        }
        if !self.can_destroy_blocks_in_creative {
            tags.push((
                "can_destroy_blocks_in_creative",
                mcrs_minecraft_nbt::BYTE_ID,
            ));
        }
        tags
    }

    fn samples() -> Vec<Self> {
        vec![
            Tool::default(),
            Tool {
                rules: vec![
                    ToolRule {
                        blocks: tag_set("mineable/pickaxe"),
                        speed: Some(8.0),
                        correct_for_drops: Some(true),
                    },
                    ToolRule {
                        blocks: list_set(&["stone", "dirt"]),
                        speed: None,
                        correct_for_drops: None,
                    },
                    ToolRule {
                        blocks: one_set("stone"),
                        speed: None,
                        correct_for_drops: Some(false),
                    },
                ],
                default_mining_speed: 4.0,
                damage_per_block: Bounded(2),
                can_destroy_blocks_in_creative: false,
            },
        ]
    }
}

impl Sample for Repairable {
    fn nbt_tags(&self) -> Vec<(&'static str, u8)> {
        vec![("", COMPOUND_ID), ("items", holder_set_tag(&self.items))]
    }

    fn samples() -> Vec<Self> {
        vec![
            Repairable {
                items: tag_set("planks"),
            },
            Repairable {
                items: one_set("diamond_sword"),
            },
            Repairable {
                items: list_set(&["stone", "apple"]),
            },
        ]
    }
}

impl Sample for MobVisibility {
    fn nbt_tags(&self) -> Vec<(&'static str, u8)> {
        vec![
            ("", COMPOUND_ID),
            (
                "targeting_entity_types",
                holder_set_tag(&self.targeting_entity_types),
            ),
            ("visibility", FLOAT_ID),
        ]
    }

    fn samples() -> Vec<Self> {
        vec![
            MobVisibility {
                targeting_entity_types: tag_set("skeletons"),
                visibility: 0.0,
            },
            MobVisibility {
                targeting_entity_types: one_set("zombie"),
                visibility: 0.5,
            },
            MobVisibility {
                targeting_entity_types: list_set(&["zombie", "pig"]),
                visibility: MAX_MOB_VISIBILITY,
            },
        ]
    }
}

impl Sample for ProvidesBannerPatterns {
    fn nbt_tags(&self) -> Vec<(&'static str, u8)> {
        vec![("", holder_set_tag(&self.0))]
    }

    fn samples() -> Vec<Self> {
        vec![
            ProvidesBannerPatterns(tag_set("pattern_item/globe")),
            ProvidesBannerPatterns(one_set("globe")),
            ProvidesBannerPatterns(list_set(&["globe", "creeper"])),
        ]
    }
}

impl Sample for SuspiciousStewEffects {
    fn nbt_tags(&self) -> Vec<(&'static str, u8)> {
        vec![("", LIST_ID)]
    }

    fn samples() -> Vec<Self> {
        vec![
            SuspiciousStewEffects::default(),
            SuspiciousStewEffects(vec![StewEntry {
                id: entry("speed"),
                duration: DEFAULT_STEW_DURATION,
            }]),
            SuspiciousStewEffects(vec![
                StewEntry {
                    id: entry("speed"),
                    duration: 1,
                },
                StewEntry {
                    id: entry("slowness"),
                    duration: 200,
                },
            ]),
        ]
    }
}

macro_rules! registry_key_component_samples {
    ($($ty:ident [$($sample:literal),+]),* $(,)?) => {$(
        impl Sample for $ty {
            fn nbt_tags(&self) -> Vec<(&'static str, u8)> {
                vec![("", mcrs_minecraft_nbt::STRING_ID)]
            }

            fn samples() -> Vec<Self> {
                vec![$($ty(entry($sample))),+]
            }
        }
    )*};
}
pub(super) use registry_key_component_samples;

registry_key_component_samples! {
    DamageTypeRef ["in_fire", "lava"],
    BlockTransformerRef ["axe", "shovel"],
}

pub(in crate::harness) fn holder_set_tag<T>(set: &IdSet<T>) -> u8 {
    match set {
        IdSet::List(entries) if entries.len() != 1 => LIST_ID,
        _ => STRING_ID,
    }
}
