use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;

use crate::by_type::by_type;
use crate::entity_type_table::FIRE_IMMUNE;

#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FireImmune(pub bool);

impl FireImmune {
    #[must_use]
    pub fn of_entity(own: Option<&Self>, entity_type: Option<&EntityType>) -> bool {
        own.copied()
            .or_else(|| entity_type.map(|&entity_type| Self::of(entity_type)))
            .is_some_and(|immune| immune.0)
    }

    #[must_use]
    pub const fn of(entity_type: EntityType) -> Self {
        Self(matches!(by_type(&FIRE_IMMUNE, entity_type), Some(true)))
    }
}
