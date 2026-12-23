use mcrs_molang::Rate;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum EngineVariable {
    AttackTime,
    GlidingSpeedValue,
    SwimAmount,
    DamageNearbyMobs,
    PlayerXRotation,
    IsFirstPerson,
    MapFaceIcon,
    IsPaperdoll,
}

impl EngineVariable {
    pub(crate) const ALL: [Self; 8] = [
        Self::AttackTime,
        Self::GlidingSpeedValue,
        Self::SwimAmount,
        Self::DamageNearbyMobs,
        Self::PlayerXRotation,
        Self::IsFirstPerson,
        Self::MapFaceIcon,
        Self::IsPaperdoll,
    ];

    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::AttackTime => "attack_time",
            Self::GlidingSpeedValue => "gliding_speed_value",
            Self::SwimAmount => "swim_amount",
            Self::DamageNearbyMobs => "damage_nearby_mobs",
            Self::PlayerXRotation => "player_x_rotation",
            Self::IsFirstPerson => "is_first_person",
            Self::MapFaceIcon => "map_face_icon",
            Self::IsPaperdoll => "is_paperdoll",
        }
    }

    #[must_use]
    pub const fn rate(self) -> Rate {
        match self {
            Self::AttackTime | Self::SwimAmount | Self::PlayerXRotation => Rate::EntityFrame,
            Self::GlidingSpeedValue
            | Self::DamageNearbyMobs
            | Self::IsFirstPerson
            | Self::MapFaceIcon
            | Self::IsPaperdoll => Rate::EntityTick,
        }
    }

    #[must_use]
    pub const fn default_value(self) -> f32 {
        match self {
            Self::GlidingSpeedValue => 1.0,
            _ => 0.0,
        }
    }
}
