use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;

#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
#[cfg_attr(feature = "bevy", component(immutable))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FluidTest {
    BeforeMove,
    AfterMove,
}

impl FluidTest {
    #[must_use]
    pub const fn of(kind: EntityType) -> Option<Self> {
        Some(match kind {
            EntityType::FallingBlock
            | EntityType::EndCrystal
            | EntityType::ItemFrame
            | EntityType::GlowItemFrame
            | EntityType::Painting
            | EntityType::LeashKnot
            | EntityType::Cushion
            | EntityType::Interaction
            | EntityType::BlockDisplay
            | EntityType::ItemDisplay
            | EntityType::TextDisplay
            | EntityType::Marker => return None,
            EntityType::Item
            | EntityType::Tnt
            | EntityType::Arrow
            | EntityType::SpectralArrow
            | EntityType::Trident
            | EntityType::Snowball
            | EntityType::Egg
            | EntityType::EnderPearl
            | EntityType::SplashPotion
            | EntityType::LingeringPotion
            | EntityType::ExperienceBottle
            | EntityType::Fireball
            | EntityType::SmallFireball
            | EntityType::WindCharge
            | EntityType::BreezeWindCharge
            | EntityType::DragonFireball
            | EntityType::WitherSkull
            | EntityType::Minecart
            | EntityType::ChestMinecart
            | EntityType::FurnaceMinecart
            | EntityType::HopperMinecart
            | EntityType::TntMinecart
            | EntityType::SpawnerMinecart
            | EntityType::CommandBlockMinecart => Self::AfterMove,
            _ => Self::BeforeMove,
        })
    }
}
