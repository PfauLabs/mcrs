use core::num::NonZero;

use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;

use crate::by_type::by_type;
use crate::entity_type_table::TRACKING_RANGES;

#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrackingRange(pub u32);

impl TrackingRange {
    #[must_use]
    pub const fn of(entity_type: EntityType) -> Self {
        match by_type(&TRACKING_RANGES, entity_type) {
            Some(columns) => Self(columns),
            None => Self(0),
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
            EntityType::Tnt => Self::ticks(10),
            EntityType::Item | EntityType::FallingBlock | EntityType::ExperienceOrb => {
                Self::ticks(20)
            }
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
