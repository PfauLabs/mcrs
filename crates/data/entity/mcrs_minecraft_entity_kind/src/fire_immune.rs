use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;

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
        Self(matches!(
            entity_type,
            EntityType::ZombifiedPiglin | EntityType::Warden | EntityType::Tnt
        ))
    }
}
