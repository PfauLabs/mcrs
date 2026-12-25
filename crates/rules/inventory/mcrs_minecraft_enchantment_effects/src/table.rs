use core::fmt;

use mcrs_minecraft_enchantment::Enchantments;
use mcrs_minecraft_enchantment::level_based_value::LevelBasedValue;
use mcrs_minecraft_enchantment_file::{AttributeEffect, EffectSide, ValueEffect};
use mcrs_minecraft_enchantment_key::enchantment_effect_component_type_keys::EnchantmentEffectComponentType;
use mcrs_minecraft_enchantment_key::enchantment_entity_effect_type_keys::EnchantmentEntityEffectType;
use mcrs_minecraft_enchantment_key::registry_keys::Enchantment;
use mcrs_minecraft_entity_data_key::registry_keys::DamageType;
use mcrs_minecraft_item_equipment::EquipmentSlot;
use mcrs_minecraft_loot_condition::Condition;
use mcrs_minecraft_mob_effect_key::mob_effect_keys::MobEffect;
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_resource_id::Id;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct EnchantmentEffects {
    pub(crate) by_enchantment: Vec<BakedEnchantment>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnsupportedEffect {
    pub enchantment: ResourceLocationBuf,
    pub component: EnchantmentEffectComponentType,
    pub position: usize,
}

impl fmt::Display for UnsupportedEffect {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "enchantment {}, {:?}, effect {}: the requirements read a fact that a hit does not \
             give; the effect does not apply",
            self.enchantment, self.component, self.position
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IdleActions {
    pub enchantment: ResourceLocationBuf,
    pub kinds: Vec<EnchantmentEntityEffectType>,
}

impl fmt::Display for IdleActions {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} ({:?})", self.enchantment, self.kinds)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct BakedEnchantment {
    pub(crate) slots: Vec<EquipmentSlot>,
    pub(crate) components: Vec<EnchantmentEffectComponentType>,
    pub(crate) item_damage: Vec<BakedConditional>,
    pub(crate) damage: Vec<BakedConditional>,
    pub(crate) damage_protection: Vec<BakedConditional>,
    pub(crate) attributes: Vec<AttributeEffect>,
    pub(crate) post_attack_of_victim: Vec<BakedConditional<BakedTargeted>>,
    pub(crate) post_attack_of_attacker: Vec<BakedConditional<BakedTargeted>>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct BakedConditional<E = ValueEffect> {
    pub(crate) requirements: Option<Condition>,
    pub(crate) effect: E,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct BakedTargeted {
    pub(crate) affected: EffectSide,
    pub(crate) actions: Vec<BakedAction>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum BakedAction {
    Damage {
        damage_type: Id<DamageType>,
        min: LevelBasedValue,
        max: LevelBasedValue,
    },
    Wear {
        amount: LevelBasedValue,
    },
    Status {
        kinds: Vec<MobEffect>,
        min_duration: LevelBasedValue,
        max_duration: LevelBasedValue,
        min_amplifier: LevelBasedValue,
        max_amplifier: LevelBasedValue,
    },
}

impl EnchantmentEffects {
    #[must_use]
    pub fn any_has(
        &self,
        enchantments: &Enchantments<'_>,
        effect: EnchantmentEffectComponentType,
    ) -> bool {
        enchantments.iter().any(|entry| {
            self.of(entry.enchantment)
                .is_some_and(|baked| baked.components.contains(&effect))
        })
    }

    pub(crate) fn of(&self, enchantment: Id<Enchantment>) -> Option<&BakedEnchantment> {
        self.by_enchantment.get(enchantment.index())
    }
}
