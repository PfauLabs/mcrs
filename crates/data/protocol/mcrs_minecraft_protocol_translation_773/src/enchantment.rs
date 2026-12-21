use mcrs_minecraft_protocol::nbt::nbt_tag::NbtTag;
use mcrs_minecraft_protocol_translation_rules::{drop_effects, source_only};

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

const TYPE: &str = "type";

pub(crate) fn down(body: &mut NbtTag) -> u64 {
    drop_effects(body, source_only_component, TYPE, source_only_type)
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
