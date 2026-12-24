use core::num::NonZero;

use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;

#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrackingRange(pub u32);

impl TrackingRange {
    #[must_use]
    pub const fn of(entity_type: EntityType) -> Self {
        match entity_type {
            EntityType::Arrow | EntityType::Snowball => Self(4),
            EntityType::Item | EntityType::ExperienceOrb => Self(6),
            EntityType::Cat | EntityType::ZombifiedPiglin => Self(8),
            EntityType::Warden => Self(16),
            EntityType::Player => Self(32),
            _ => Self(10),
        }
    }
}

#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdateInterval {
    Ticks(NonZero<u32>),
    Never,
}

impl UpdateInterval {
    const NEVER_TICKS: u32 = i32::MAX.cast_unsigned();

    #[must_use]
    pub const fn ticks(ticks: u32) -> Self {
        match NonZero::new(ticks) {
            None => Self::Ticks(NonZero::<u32>::MIN),
            Some(ticks) if ticks.get() == Self::NEVER_TICKS => Self::Never,
            Some(ticks) => Self::Ticks(ticks),
        }
    }

    #[must_use]
    pub const fn of(entity_type: EntityType) -> Self {
        match entity_type {
            EntityType::TextDisplay | EntityType::BlockDisplay | EntityType::ItemDisplay => {
                Self::ticks(1)
            }
            EntityType::ItemFrame | EntityType::GlowItemFrame => Self::Never,
            EntityType::Player => Self::ticks(2),
            EntityType::Tnt | EntityType::Snowball => Self::ticks(10),
            EntityType::Item
            | EntityType::FallingBlock
            | EntityType::ExperienceOrb
            | EntityType::Arrow => Self::ticks(20),
            _ => Self::ticks(3),
        }
    }
}

#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TracksVelocity(pub bool);

impl TracksVelocity {
    #[must_use]
    pub const fn of(entity_type: EntityType) -> Self {
        Self(!matches!(
            entity_type,
            EntityType::Player | EntityType::ItemFrame | EntityType::GlowItemFrame
        ))
    }
}
