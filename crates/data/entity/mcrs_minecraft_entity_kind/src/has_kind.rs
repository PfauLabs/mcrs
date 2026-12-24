use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;

use crate::life::LivingKind;

#[must_use]
pub const fn has_kind(entity_type: EntityType) -> bool {
    LivingKind::of(entity_type).is_some()
        || matches!(
            entity_type,
            EntityType::Item
                | EntityType::FallingBlock
                | EntityType::Tnt
                | EntityType::ExperienceOrb
                | EntityType::TextDisplay
                | EntityType::BlockDisplay
                | EntityType::ItemDisplay
                | EntityType::Interaction
                | EntityType::ItemFrame
                | EntityType::GlowItemFrame
                | EntityType::Arrow
                | EntityType::Snowball
        )
}
