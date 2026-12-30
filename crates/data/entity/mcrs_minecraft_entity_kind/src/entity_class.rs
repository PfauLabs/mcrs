use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;

use crate::by_type::by_type;
use crate::entity_type_table::{ALLOWED_IN_PEACEFUL, CLASSES, EntityClass, SUMMONABLE};

#[must_use]
pub const fn is_living(entity_type: EntityType) -> bool {
    matches!(
        by_type(&CLASSES, entity_type),
        Some(EntityClass::Living | EntityClass::Mob)
    )
}

#[must_use]
pub const fn is_mob(entity_type: EntityType) -> bool {
    matches!(by_type(&CLASSES, entity_type), Some(EntityClass::Mob))
}

#[must_use]
pub const fn is_tame(entity_type: EntityType) -> bool {
    matches!(entity_type, EntityType::Cat | EntityType::Wolf)
}

#[must_use]
pub const fn is_allowed_in_peaceful(entity_type: EntityType) -> bool {
    matches!(by_type(&ALLOWED_IN_PEACEFUL, entity_type), Some(true))
}

#[must_use]
pub const fn is_summonable(entity_type: EntityType) -> bool {
    matches!(by_type(&SUMMONABLE, entity_type), Some(true))
}
