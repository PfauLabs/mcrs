use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TargetClass {
    Invalid,
    Ignored,
    Attackable,
}

impl TargetClass {
    pub(crate) const fn of(kind: EntityType) -> Self {
        match kind {
            EntityType::Item
            | EntityType::ExperienceOrb
            | EntityType::Arrow
            | EntityType::SpectralArrow
            | EntityType::Trident => Self::Invalid,
            EntityType::FallingBlock | EntityType::FireworkRocket | EntityType::EyeOfEnder => {
                Self::Ignored
            }
            _ => Self::Attackable,
        }
    }
}
