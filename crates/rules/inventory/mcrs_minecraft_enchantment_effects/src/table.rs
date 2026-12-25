use core::fmt;

use mcrs_minecraft_enchantment::Enchantments;
use mcrs_minecraft_enchantment_file::{AttributeEffect, ValueEffect};
use mcrs_minecraft_enchantment_key::enchantment_effect_component_type_keys::EnchantmentEffectComponentType;
use mcrs_minecraft_enchantment_key::registry_keys::Enchantment;
use mcrs_minecraft_item_equipment::EquipmentSlot;
use mcrs_minecraft_loot_condition::Condition;
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_resource_id::Id;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct EnchantmentEffects {
    pub(crate) by_enchantment: Vec<BakedEnchantment>,
    pub(crate) unsupported: Vec<UnsupportedEffect>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnsupportedEffect {
    pub enchantment: ResourceLocationBuf,
    pub component: EnchantmentEffectComponentType,
}

impl fmt::Display for UnsupportedEffect {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "enchantment {}, {:?}: the requirements read a fact that a hit does not give; \
             the effect does not apply",
            self.enchantment, self.component
        )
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
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct BakedConditional {
    pub(crate) requirements: Option<Condition>,
    pub(crate) effect: ValueEffect,
}

impl EnchantmentEffects {
    #[must_use]
    pub fn unsupported(&self) -> &[UnsupportedEffect] {
        &self.unsupported
    }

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
