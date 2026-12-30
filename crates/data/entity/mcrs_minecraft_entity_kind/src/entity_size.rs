use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;

use crate::by_type::by_type;
use crate::entity_type_table::{BABY_SIZES, SIZES};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EntitySize {
    pub width: f32,
    pub height: f32,
    pub eye_height: f32,
}

impl EntitySize {
    #[must_use]
    pub const fn new(width: f32, height: f32, eye_height: f32) -> Self {
        Self {
            width,
            height,
            eye_height,
        }
    }

    #[must_use]
    pub const fn of(entity_type: EntityType) -> Self {
        match by_type(&SIZES, entity_type) {
            Some([width, height, eye_height]) => Self::new(width, height, eye_height),
            None => Self::new(0.0, 0.0, 0.0),
        }
    }

    #[must_use]
    pub const fn baby_of(entity_type: EntityType) -> Option<Self> {
        match by_type(&BABY_SIZES, entity_type) {
            Some(Some([width, height, eye_height])) => Some(Self::new(width, height, eye_height)),
            _ => None,
        }
    }
}
