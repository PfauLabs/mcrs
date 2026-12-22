use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;

use crate::entity_size_table::ENTITY_SIZES;

#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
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
        match ENTITY_SIZES.split_at_checked(entity_type.id().number() as usize) {
            Some((_, [[width, height, eye_height], ..])) => Self::new(*width, *height, *eye_height),
            _ => Self::new(0.0, 0.0, 0.0),
        }
    }
}
