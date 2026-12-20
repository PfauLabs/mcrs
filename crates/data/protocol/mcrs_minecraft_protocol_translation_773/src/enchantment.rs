use mcrs_minecraft_protocol::nbt::nbt_tag::NbtTag;

use mcrs_minecraft_enchantment_key::enchantment_effect_component_type_keys::{
    ENCHANTMENT_EFFECT_COMPONENT_TYPE_773, ENCHANTMENT_EFFECT_COMPONENT_TYPE_774,
    EnchantmentEffectComponentType,
};
use mcrs_minecraft_enchantment_key::enchantment_entity_effect_type_keys::{
    ENCHANTMENT_ENTITY_EFFECT_TYPE_773, ENCHANTMENT_ENTITY_EFFECT_TYPE_774,
    EnchantmentEntityEffectType,
};
use mcrs_minecraft_enchantment_key::enchantment_level_based_value_type_keys::{
    ENCHANTMENT_LEVEL_BASED_VALUE_TYPE_773, ENCHANTMENT_LEVEL_BASED_VALUE_TYPE_774,
    EnchantmentLevelBasedValueType,
};
use mcrs_minecraft_enchantment_key::enchantment_location_based_effect_type_keys::{
    ENCHANTMENT_LOCATION_BASED_EFFECT_TYPE_773, ENCHANTMENT_LOCATION_BASED_EFFECT_TYPE_774,
    EnchantmentLocationBasedEffectType,
};
use mcrs_minecraft_enchantment_key::enchantment_value_effect_type_keys::{
    ENCHANTMENT_VALUE_EFFECT_TYPE_773, ENCHANTMENT_VALUE_EFFECT_TYPE_774,
    EnchantmentValueEffectType,
};

const EFFECTS: &str = "effects";
const TYPE: &str = "type";

pub(crate) fn down(body: &mut NbtTag) -> u64 {
    let Some(NbtTag::Compound(effects)) = (match body {
        NbtTag::Compound(root) => root
            .child_tags
            .iter_mut()
            .find(|(name, _)| name == EFFECTS)
            .map(|(_, effects)| effects),
        _ => None,
    }) else {
        return 0;
    };
    let mut removed = 0u64;
    effects.child_tags.retain_mut(|(component, value)| {
        if source_only_component(component)
            || (!matches!(value, NbtTag::List(_)) && has_source_only(value))
        {
            removed = removed.saturating_add(1);
            return false;
        }
        if let NbtTag::List(parts) = value {
            parts.retain(|part| {
                let kept = !has_source_only(part);
                if !kept {
                    removed = removed.saturating_add(1);
                }
                kept
            });
        }
        true
    });
    removed
}

fn has_source_only(tag: &NbtTag) -> bool {
    match tag {
        NbtTag::Compound(compound) => compound.child_tags.iter().any(|(name, child)| {
            let typed = name == TYPE
                && matches!(child, NbtTag::String(kind)
                    if source_only_type(kind));
            typed || has_source_only(child)
        }),
        NbtTag::List(list) => list.iter().any(has_source_only),
        _ => false,
    }
}

fn source_only_component(name: &str) -> bool {
    EnchantmentEffectComponentType::read(name).is_some_and(|key| {
        ENCHANTMENT_EFFECT_COMPONENT_TYPE_774.id(key).is_some()
            && ENCHANTMENT_EFFECT_COMPONENT_TYPE_773.id(key).is_none()
    })
}

fn source_only_type(name: &str) -> bool {
    EnchantmentEntityEffectType::read(name).is_some_and(|key| {
        ENCHANTMENT_ENTITY_EFFECT_TYPE_774.id(key).is_some()
            && ENCHANTMENT_ENTITY_EFFECT_TYPE_773.id(key).is_none()
    }) || EnchantmentLocationBasedEffectType::read(name).is_some_and(|key| {
        ENCHANTMENT_LOCATION_BASED_EFFECT_TYPE_774.id(key).is_some()
            && ENCHANTMENT_LOCATION_BASED_EFFECT_TYPE_773.id(key).is_none()
    }) || EnchantmentLevelBasedValueType::read(name).is_some_and(|key| {
        ENCHANTMENT_LEVEL_BASED_VALUE_TYPE_774.id(key).is_some()
            && ENCHANTMENT_LEVEL_BASED_VALUE_TYPE_773.id(key).is_none()
    }) || EnchantmentValueEffectType::read(name).is_some_and(|key| {
        ENCHANTMENT_VALUE_EFFECT_TYPE_774.id(key).is_some()
            && ENCHANTMENT_VALUE_EFFECT_TYPE_773.id(key).is_none()
    })
}
