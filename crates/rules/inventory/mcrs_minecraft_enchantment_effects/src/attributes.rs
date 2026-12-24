use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_enchantment::Enchantments;
use mcrs_minecraft_enchantment_file::AttributeEffect;
use mcrs_minecraft_entity_attribute::InstanceModifier;
use mcrs_minecraft_item_equipment::{AttributeModifier, AttributeModifiers, EquipmentSlot};

use crate::slot_match::holds;
use crate::table::EnchantmentEffects;

pub fn stack_modifiers(
    effects: &EnchantmentEffects,
    listed: Option<AttributeModifiers<'_>>,
    held: Option<Enchantments<'_>>,
    slot: EquipmentSlot,
    out: &mut Vec<(Attribute, InstanceModifier)>,
) {
    if let Some(listed) = listed {
        out.extend(
            listed
                .iter()
                .filter(|modifier| holds(modifier.slot, slot))
                .filter_map(|modifier| component_modifier(&modifier)),
        );
    }
    for entry in held.iter().flat_map(Enchantments::iter) {
        let Some(baked) = effects.of(entry.enchantment) else {
            continue;
        };
        if !baked.slots.contains(&slot) {
            continue;
        }
        let level = i32::from(entry.level.get());
        out.extend(
            baked
                .attributes
                .iter()
                .filter_map(|effect| enchantment_modifier(effect, level, slot)),
        );
    }
}

fn component_modifier(_modifier: &AttributeModifier<'_>) -> Option<(Attribute, InstanceModifier)> {
    None
}

fn enchantment_modifier(
    _effect: &AttributeEffect,
    _level: i32,
    _slot: EquipmentSlot,
) -> Option<(Attribute, InstanceModifier)> {
    None
}
