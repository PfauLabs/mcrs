use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;

#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WalkTargetFactor(pub f32);

impl WalkTargetFactor {
    #[must_use]
    pub const fn of(entity_type: EntityType) -> Self {
        match entity_type {
            EntityType::Frog => Self(25.0),
            _ => Self(4.0),
        }
    }
}
