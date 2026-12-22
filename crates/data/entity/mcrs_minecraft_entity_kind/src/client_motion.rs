use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;

#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ClientMotion {
    Replayed,
    Simulated(PreciseSync),
}

impl ClientMotion {
    #[must_use]
    pub const fn of(entity_type: EntityType) -> Self {
        match entity_type {
            EntityType::Item => Self::Simulated(PreciseSync::LostPrecision),
            EntityType::FallingBlock | EntityType::Tnt => {
                Self::Simulated(PreciseSync::AfterCollision)
            }
            EntityType::ExperienceOrb => Self::Simulated(PreciseSync::Never),
            _ => Self::Replayed,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum PreciseSync {
    Never,
    AfterCollision,
    LostPrecision,
}
