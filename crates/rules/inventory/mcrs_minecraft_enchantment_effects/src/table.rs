use mcrs_minecraft_enchantment::Enchantments;
use mcrs_minecraft_enchantment_file::{AttributeEffect, ValueEffect};
use mcrs_minecraft_enchantment_key::enchantment_effect_component_type_keys::EnchantmentEffectComponentType;
use mcrs_minecraft_enchantment_key::registry_keys::Enchantment;
use mcrs_minecraft_item_equipment::EquipmentSlot;
use mcrs_minecraft_loot_condition::Condition;
use mcrs_minecraft_resource_id::Id;

#[cfg_attr(feature = "bevy", derive(bevy_ecs::resource::Resource))]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EnchantmentEffects {
    pub(crate) by_enchantment: Vec<BakedEnchantment>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct BakedEnchantment {
    pub(crate) slots: Vec<EquipmentSlot>,
    pub(crate) components: Vec<EnchantmentEffectComponentType>,
    pub(crate) item_damage: Vec<BakedValueEffect>,
    pub(crate) attributes: Vec<AttributeEffect>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct BakedValueEffect {
    pub(crate) requirements: Option<Condition>,
    pub(crate) effect: ValueEffect,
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
