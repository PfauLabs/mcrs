use mcrs_minecraft_attribute_key::attribute_keys::{ATTRIBUTE_772, ATTRIBUTE_773, ATTRIBUTE_774};
use mcrs_minecraft_block_key::block_entity_type_keys::{
    BLOCK_ENTITY_TYPE_772, BLOCK_ENTITY_TYPE_773, BLOCK_ENTITY_TYPE_774,
};
use mcrs_minecraft_entity_type_key::entity_type_keys::{
    ENTITY_TYPE_772, ENTITY_TYPE_773, ENTITY_TYPE_774,
};
use mcrs_minecraft_item_component_key::consume_effect_type_keys::{
    CONSUME_EFFECT_TYPE_772, CONSUME_EFFECT_TYPE_773, CONSUME_EFFECT_TYPE_774,
};
use mcrs_minecraft_item_component_key::data_component_predicate_type_keys::{
    DATA_COMPONENT_PREDICATE_TYPE_772, DATA_COMPONENT_PREDICATE_TYPE_773,
    DATA_COMPONENT_PREDICATE_TYPE_774,
};
use mcrs_minecraft_item_component_key::data_component_type_keys::{
    DATA_COMPONENT_TYPE_772, DATA_COMPONENT_TYPE_773, DATA_COMPONENT_TYPE_774,
};
use mcrs_minecraft_item_shape::NameTable;

use mcrs_minecraft_protocol_layout::registry_ids;

#[must_use]
pub fn names_772(table: NameTable) -> Option<&'static [&'static str]> {
    match table {
        NameTable::Attribute => Some(ATTRIBUTE_772.names()),
        NameTable::BlockEntityType => Some(BLOCK_ENTITY_TYPE_772.names()),
        NameTable::ConsumeEffectType => Some(CONSUME_EFFECT_TYPE_772.names()),
        NameTable::DataComponentPredicateType => Some(DATA_COMPONENT_PREDICATE_TYPE_772.names()),
        NameTable::DataComponentType => Some(DATA_COMPONENT_TYPE_772.names()),
        NameTable::DecoratedPotPattern => {
            Some(registry_ids::v772::decorated_pot_pattern::KEYS.as_slice())
        }
        NameTable::EntityType => Some(ENTITY_TYPE_772.names()),
        _ => None,
    }
}

#[must_use]
pub fn names_773(table: NameTable) -> Option<&'static [&'static str]> {
    match table {
        NameTable::Attribute => Some(ATTRIBUTE_773.names()),
        NameTable::BlockEntityType => Some(BLOCK_ENTITY_TYPE_773.names()),
        NameTable::ConsumeEffectType => Some(CONSUME_EFFECT_TYPE_773.names()),
        NameTable::DataComponentPredicateType => Some(DATA_COMPONENT_PREDICATE_TYPE_773.names()),
        NameTable::DataComponentType => Some(DATA_COMPONENT_TYPE_773.names()),
        NameTable::DecoratedPotPattern => {
            Some(registry_ids::v773::decorated_pot_pattern::KEYS.as_slice())
        }
        NameTable::EntityType => Some(ENTITY_TYPE_773.names()),
        _ => None,
    }
}

#[must_use]
pub fn names_774(table: NameTable) -> Option<&'static [&'static str]> {
    match table {
        NameTable::Attribute => Some(ATTRIBUTE_774.names()),
        NameTable::BlockEntityType => Some(BLOCK_ENTITY_TYPE_774.names()),
        NameTable::ConsumeEffectType => Some(CONSUME_EFFECT_TYPE_774.names()),
        NameTable::DataComponentPredicateType => Some(DATA_COMPONENT_PREDICATE_TYPE_774.names()),
        NameTable::DataComponentType => Some(DATA_COMPONENT_TYPE_774.names()),
        NameTable::DecoratedPotPattern => {
            Some(registry_ids::v774::decorated_pot_pattern::KEYS.as_slice())
        }
        NameTable::EntityType => Some(ENTITY_TYPE_774.names()),
        _ => None,
    }
}
