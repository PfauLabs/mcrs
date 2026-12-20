use mcrs_minecraft_protocol::nbt::nbt_tag::NbtTag;
use mcrs_minecraft_protocol_translation_rules::source_only;

use mcrs_minecraft_enchantment_key::enchantment_effect_component_type_keys::{
    ENCHANTMENT_EFFECT_COMPONENT_TYPE_773, ENCHANTMENT_EFFECT_COMPONENT_TYPE_774,
};
use mcrs_minecraft_enchantment_key::enchantment_entity_effect_type_keys::{
    ENCHANTMENT_ENTITY_EFFECT_TYPE_773, ENCHANTMENT_ENTITY_EFFECT_TYPE_774,
};
use mcrs_minecraft_enchantment_key::enchantment_level_based_value_type_keys::{
    ENCHANTMENT_LEVEL_BASED_VALUE_TYPE_773, ENCHANTMENT_LEVEL_BASED_VALUE_TYPE_774,
};
use mcrs_minecraft_enchantment_key::enchantment_location_based_effect_type_keys::{
    ENCHANTMENT_LOCATION_BASED_EFFECT_TYPE_773, ENCHANTMENT_LOCATION_BASED_EFFECT_TYPE_774,
};
use mcrs_minecraft_enchantment_key::enchantment_value_effect_type_keys::{
    ENCHANTMENT_VALUE_EFFECT_TYPE_773, ENCHANTMENT_VALUE_EFFECT_TYPE_774,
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
    source_only(
        ENCHANTMENT_EFFECT_COMPONENT_TYPE_774.names(),
        ENCHANTMENT_EFFECT_COMPONENT_TYPE_773.names(),
        name,
    )
}

fn source_only_type(name: &str) -> bool {
    source_only(
        ENCHANTMENT_ENTITY_EFFECT_TYPE_774.names(),
        ENCHANTMENT_ENTITY_EFFECT_TYPE_773.names(),
        name,
    ) || source_only(
        ENCHANTMENT_LOCATION_BASED_EFFECT_TYPE_774.names(),
        ENCHANTMENT_LOCATION_BASED_EFFECT_TYPE_773.names(),
        name,
    ) || source_only(
        ENCHANTMENT_LEVEL_BASED_VALUE_TYPE_774.names(),
        ENCHANTMENT_LEVEL_BASED_VALUE_TYPE_773.names(),
        name,
    ) || source_only(
        ENCHANTMENT_VALUE_EFFECT_TYPE_774.names(),
        ENCHANTMENT_VALUE_EFFECT_TYPE_773.names(),
        name,
    )
}
