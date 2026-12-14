use crate::ValueRange;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AttributeDefinition {
    pub default: f64,
    pub range: ValueRange,
    pub syncable: bool,
}

#[derive(Clone, Copy)]
enum Sync {
    Synced,
    ServerOnly,
}

const fn definition(default: f64, min: f64, max: f64, sync: Sync) -> AttributeDefinition {
    AttributeDefinition {
        default,
        range: ValueRange { min, max },
        syncable: matches!(sync, Sync::Synced),
    }
}

impl crate::attribute_keys::Attribute {
    pub const fn definition(self) -> AttributeDefinition {
        match self {
            Self::AirDragModifier => definition(1.0, 0.0, 2048.0, Sync::Synced),
            Self::Armor => definition(0.0, 0.0, 30.0, Sync::Synced),
            Self::ArmorToughness => definition(0.0, 0.0, 20.0, Sync::Synced),
            Self::AttackDamage => definition(2.0, 0.0, 2048.0, Sync::ServerOnly),
            Self::AttackKnockback => definition(0.0, 0.0, 5.0, Sync::ServerOnly),
            Self::AttackSpeed => definition(4.0, 0.0, 1024.0, Sync::Synced),
            Self::BelowNameDistance => definition(10.0, 0.0, 512.0, Sync::Synced),
            Self::BlockBreakSpeed => definition(1.0, 0.0, 1024.0, Sync::Synced),
            Self::BlockInteractionRange => definition(4.5, 0.0, 64.0, Sync::Synced),
            Self::Bounciness => definition(0.0, 0.0, 1.0, Sync::Synced),
            Self::BurningTime => definition(1.0, 0.0, 1024.0, Sync::Synced),
            Self::CameraDistance => definition(4.0, 0.0, 32.0, Sync::Synced),
            Self::ExplosionKnockbackResistance => definition(0.0, 0.0, 1.0, Sync::Synced),
            Self::EntityInteractionRange => definition(3.0, 0.0, 64.0, Sync::Synced),
            Self::FallDamageMultiplier => definition(1.0, 0.0, 100.0, Sync::Synced),
            Self::FlyingSpeed => definition(0.4, 0.0, 1024.0, Sync::Synced),
            Self::FollowRange => definition(32.0, 0.0, 2048.0, Sync::ServerOnly),
            Self::FrictionModifier => definition(1.0, 0.0, 2048.0, Sync::Synced),
            Self::Gravity => definition(0.08, -1.0, 1.0, Sync::Synced),
            Self::JumpStrength => definition(0.42_f32 as f64, 0.0, 32.0, Sync::Synced),
            Self::KnockbackResistance => definition(0.0, -2.0, 1.0, Sync::ServerOnly),
            Self::Luck => definition(0.0, -1024.0, 1024.0, Sync::Synced),
            Self::MaxAbsorption => definition(0.0, 0.0, 2048.0, Sync::Synced),
            Self::MaxHealth => definition(20.0, 1.0, 1024.0, Sync::Synced),
            Self::MiningEfficiency => definition(0.0, 0.0, 1024.0, Sync::Synced),
            Self::MovementEfficiency => definition(0.0, 0.0, 1.0, Sync::Synced),
            Self::MovementSpeed => definition(0.7, 0.0, 1024.0, Sync::Synced),
            Self::NameTagDistance => definition(64.0, 0.0, 512.0, Sync::Synced),
            Self::OxygenBonus => definition(0.0, 0.0, 1024.0, Sync::Synced),
            Self::SafeFallDistance => definition(3.0, -1024.0, 1024.0, Sync::Synced),
            Self::Scale => definition(1.0, 0.0625, 16.0, Sync::Synced),
            Self::SneakingSpeed => definition(0.3, 0.0, 1.0, Sync::Synced),
            Self::SpawnReinforcements => definition(0.0, 0.0, 1.0, Sync::ServerOnly),
            Self::StepHeight => definition(0.6, 0.0, 10.0, Sync::Synced),
            Self::SubmergedMiningSpeed => definition(0.2, 0.0, 20.0, Sync::Synced),
            Self::SweepingDamageRatio => definition(0.0, 0.0, 1.0, Sync::Synced),
            Self::TemptRange => definition(10.0, 0.0, 2048.0, Sync::ServerOnly),
            Self::WaterMovementEfficiency => definition(0.0, 0.0, 1.0, Sync::Synced),
            Self::WaypointTransmitRange => definition(0.0, 0.0, 60000000.0, Sync::ServerOnly),
            Self::WaypointReceiveRange => definition(0.0, 0.0, 60000000.0, Sync::ServerOnly),
        }
    }
}
