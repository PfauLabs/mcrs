use mcrs_minecraft_engine_entity_motion_replication::EntityTarget;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TargetClass {
    Invalid,
    Ignored,
    Attackable,
}

impl TargetClass {
    pub(crate) fn of(target: &EntityTarget) -> Self {
        match target.kind {
            EntityType::Item
            | EntityType::ExperienceOrb
            | EntityType::Arrow
            | EntityType::SpectralArrow
            | EntityType::Trident => Self::Invalid,
            EntityType::FallingBlock | EntityType::FireworkRocket | EntityType::EyeOfEnder => {
                Self::Ignored
            }
            _ if target.bounds.min == target.bounds.max => Self::Ignored,
            _ => Self::Attackable,
        }
    }
}
