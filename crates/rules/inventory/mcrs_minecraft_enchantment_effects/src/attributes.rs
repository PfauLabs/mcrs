use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_enchantment::Enchantments;
use mcrs_minecraft_enchantment_file::AttributeEffect;
use mcrs_minecraft_entity_attribute::{InstanceModifier, ModifierKind};
use mcrs_minecraft_item_equipment::{AttributeModifier, AttributeModifiers, EquipmentSlot};

use crate::table::EnchantmentEffects;

pub fn stack_modifiers(
    effects: &EnchantmentEffects,
    listed: Option<AttributeModifiers<'_>>,
    held: Option<Enchantments<'_>>,
    slot: EquipmentSlot,
    out: &mut Vec<(Attribute, InstanceModifier)>,
) {
    let start = out.len();
    let mut put = |(attribute, modifier): (Attribute, InstanceModifier)| {
        let same = out
            .iter_mut()
            .skip(start)
            .find(|(held, old)| *held == attribute && old.id() == modifier.id());
        match same {
            Some((_, old)) => *old = modifier,
            None => out.push((attribute, modifier)),
        }
    };
    listed
        .iter()
        .flat_map(AttributeModifiers::iter)
        .filter(|modifier| modifier.slot.contains(slot))
        .filter_map(|modifier| component_modifier(&modifier))
        .for_each(&mut put);
    for entry in held.iter().flat_map(Enchantments::iter) {
        let Some(baked) = effects.of(entry.enchantment) else {
            continue;
        };
        if !baked.slots.contains(&slot) {
            continue;
        }
        let level = i32::from(entry.level.get());
        baked
            .attributes
            .iter()
            .filter_map(|effect| enchantment_modifier(effect, level, slot))
            .for_each(&mut put);
    }
}

fn component_modifier(modifier: &AttributeModifier<'_>) -> Option<(Attribute, InstanceModifier)> {
    let attribute = Attribute::from_protocol_id(modifier.attribute.number())?;
    let instance = InstanceModifier::new(
        modifier.id.to_buf(),
        modifier.amount,
        modifier.operation,
        ModifierKind::Transient,
    );
    Some((attribute, instance))
}

fn enchantment_modifier(
    effect: &AttributeEffect,
    level: i32,
    slot: EquipmentSlot,
) -> Option<(Attribute, InstanceModifier)> {
    let attribute = Attribute::from_protocol_id(effect.attribute.number())?;
    let instance = InstanceModifier::new(
        format!("{}/{}", effect.id, slot.name()).parse().ok()?,
        f64::from(effect.amount.calculate(level)),
        effect.operation,
        ModifierKind::Transient,
    );
    Some((attribute, instance))
}
