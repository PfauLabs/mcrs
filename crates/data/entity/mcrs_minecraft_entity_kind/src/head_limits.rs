use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;

use crate::entity_class::is_mob;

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

    #[must_use]
    pub const fn of(entity_type: EntityType) -> Option<Self> {
        match entity_type {
            EntityType::Frog => Some(Self {
                head_yaw_limit: 5.0,
                ..Self::DEFAULT
            }),
            _ if is_mob(entity_type) => Some(Self::DEFAULT),
            _ => None,
        }
    }
}

impl Default for HeadLimits {
    fn default() -> Self {
        Self::DEFAULT
    }
}
