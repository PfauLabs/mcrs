use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;

use crate::by_type::by_type;
use crate::entity_type_table::AGE_SCALES;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AgeScale(pub f32);

impl AgeScale {
    #[must_use]
    pub const fn of(entity_type: EntityType) -> Option<Self> {
        match by_type(&AGE_SCALES, entity_type) {
            Some(Some(scale)) => Some(Self(scale)),
            _ => None,
        }
    }
}
