use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;

#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LivingKind;

impl LivingKind {
    #[must_use]
    pub const fn of(entity_type: EntityType) -> Option<Self> {
        if matches!(entity_type, EntityType::Player | EntityType::ArmorStand)
            || HeadLimits::of(entity_type).is_some()
        {
            Some(Self)
        } else {
            None
        }
    }
}

#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tame;

impl Tame {
    #[must_use]
    pub const fn of(entity_type: EntityType) -> Option<Self> {
        match entity_type {
            EntityType::Cat | EntityType::Wolf => Some(Self),
            _ => None,
        }
    }
}

#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct HeadLimits {
    pub turn_speed: f32,
    pub pitch_limit: f32,
    pub head_yaw_limit: f32,
}

impl HeadLimits {
    pub const DEFAULT: Self = Self {
        turn_speed: 10.0,
        pitch_limit: 40.0,
        head_yaw_limit: 75.0,
    };

    pub(crate) const FROG: Self = Self {
        head_yaw_limit: 5.0,
        ..Self::DEFAULT
    };

    #[must_use]
    pub const fn of(entity_type: EntityType) -> Option<Self> {
        match entity_type {
            EntityType::Pig
            | EntityType::Cow
            | EntityType::Sheep
            | EntityType::Chicken
            | EntityType::Cat
            | EntityType::Wolf
            | EntityType::ZombifiedPiglin
            | EntityType::Warden
            | EntityType::Zombie
            | EntityType::Husk
            | EntityType::Drowned
            | EntityType::Skeleton
            | EntityType::Stray
            | EntityType::Spider
            | EntityType::CaveSpider
            | EntityType::Creeper
            | EntityType::Mooshroom
            | EntityType::PolarBear
            | EntityType::Villager
            | EntityType::IronGolem => Some(Self::DEFAULT),
            EntityType::Frog => Some(Self::FROG),
            _ => None,
        }
    }
}

impl Default for HeadLimits {
    fn default() -> Self {
        Self::DEFAULT
    }
}
