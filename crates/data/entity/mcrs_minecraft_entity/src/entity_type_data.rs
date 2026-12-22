use crate::ageable::is_ageable;
use crate::client_motion::{ClientMotion, PreciseSync};
use crate::entity_size::EntitySize;
use crate::life::{Life, MobData};
use mcrs_minecraft_attribute_key::AttributeBases;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;

#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct EntityTypeData {
    pub entity_type: EntityType,
    pub width: f32,
    pub height: f32,
    pub eye_height: f32,
    pub tracking_range: u32,
    pub update_interval: u32,
    pub tracks_velocity: bool,
    pub client_motion: ClientMotion,
    pub fire_immune: bool,
    pub baby_scale: Option<f32>,
    pub walk_target_factor: f32,
    pub life: Life,
    pub variant_indices: VariantIndices,
}

const MOB_DEFAULTS: EntityTypeData = EntityTypeData {
    entity_type: EntityType::Pig,
    width: 0.0,
    height: 0.0,
    eye_height: 0.0,
    tracking_range: 10,
    update_interval: EntityTypeData::DEFAULT_UPDATE_INTERVAL,
    tracks_velocity: true,
    client_motion: ClientMotion::Replayed,
    fire_immune: false,
    baby_scale: None,
    walk_target_factor: 4.0,
    life: Life::Mob(MobData::DEFAULT),
    variant_indices: VariantIndices::NONE,
};

const fn sized(entity_type: EntityType) -> EntityTypeData {
    let size = EntitySize::of(entity_type);
    EntityTypeData {
        entity_type,
        width: size.width,
        height: size.height,
        eye_height: size.eye_height,
        ..MOB_DEFAULTS
    }
}

const TAME_ANIMAL: Life = Life::Mob(MobData {
    tame: true,
    ..MobData::DEFAULT
});

impl EntityTypeData {
    pub const DEFAULT_UPDATE_INTERVAL: u32 = 3;

    pub const PIG: Self = Self {
        baby_scale: Some(0.5),
        variant_indices: VariantIndices::PIG,
        ..sized(EntityType::Pig)
    };

    pub const COW: Self = Self {
        baby_scale: Some(0.5),
        variant_indices: VariantIndices::COW,
        ..sized(EntityType::Cow)
    };

    pub const SHEEP: Self = Self {
        baby_scale: Some(0.5),
        ..sized(EntityType::Sheep)
    };

    pub const CHICKEN: Self = Self {
        variant_indices: VariantIndices::CHICKEN,
        ..sized(EntityType::Chicken)
    };

    pub const CAT: Self = Self {
        tracking_range: 8,
        baby_scale: Some(0.5),
        life: TAME_ANIMAL,
        ..sized(EntityType::Cat)
    };

    pub const WOLF: Self = Self {
        baby_scale: Some(0.5),
        life: TAME_ANIMAL,
        ..sized(EntityType::Wolf)
    };

    pub const ZOMBIFIED_PIGLIN: Self = Self {
        tracking_range: 8,
        fire_immune: true,
        ..sized(EntityType::ZombifiedPiglin)
    };

    pub const WARDEN: Self = Self {
        tracking_range: 16,
        fire_immune: true,
        ..sized(EntityType::Warden)
    };

    pub const FROG: Self = Self {
        walk_target_factor: 25.0,
        life: Life::Mob(MobData {
            head_yaw_limit: 5.0,
            ..MobData::DEFAULT
        }),
        ..sized(EntityType::Frog)
    };

    pub const PLAYER: Self = Self {
        tracking_range: 32,
        update_interval: 2,
        tracks_velocity: false,
        life: Life::Living,
        ..sized(EntityType::Player)
    };

    pub const ITEM: Self = Self {
        tracking_range: 6,
        update_interval: 20,
        client_motion: ClientMotion::Simulated(PreciseSync::LostPrecision),
        life: Life::Lifeless,
        ..sized(EntityType::Item)
    };

    pub const FALLING_BLOCK: Self = Self {
        update_interval: 20,
        client_motion: ClientMotion::Simulated(PreciseSync::AfterCollision),
        life: Life::Lifeless,
        ..sized(EntityType::FallingBlock)
    };

    pub const TNT: Self = Self {
        update_interval: 10,
        client_motion: ClientMotion::Simulated(PreciseSync::AfterCollision),
        fire_immune: true,
        life: Life::Lifeless,
        ..sized(EntityType::Tnt)
    };

    pub const EXPERIENCE_ORB: Self = Self {
        tracking_range: 6,
        update_interval: 20,
        client_motion: ClientMotion::Simulated(PreciseSync::Never),
        life: Life::Lifeless,
        ..sized(EntityType::ExperienceOrb)
    };

    pub const ALL: [&'static Self; 14] = [
        &Self::PIG,
        &Self::COW,
        &Self::SHEEP,
        &Self::CHICKEN,
        &Self::CAT,
        &Self::WOLF,
        &Self::ZOMBIFIED_PIGLIN,
        &Self::WARDEN,
        &Self::FROG,
        &Self::PLAYER,
        &Self::ITEM,
        &Self::FALLING_BLOCK,
        &Self::TNT,
        &Self::EXPERIENCE_ORB,
    ];

    #[must_use]
    pub const fn of(entity_type: EntityType) -> Option<&'static Self> {
        match entity_type {
            EntityType::Pig => Some(&Self::PIG),
            EntityType::Cow => Some(&Self::COW),
            EntityType::Sheep => Some(&Self::SHEEP),
            EntityType::Chicken => Some(&Self::CHICKEN),
            EntityType::Cat => Some(&Self::CAT),
            EntityType::Wolf => Some(&Self::WOLF),
            EntityType::ZombifiedPiglin => Some(&Self::ZOMBIFIED_PIGLIN),
            EntityType::Warden => Some(&Self::WARDEN),
            EntityType::Frog => Some(&Self::FROG),
            EntityType::Player => Some(&Self::PLAYER),
            EntityType::Item => Some(&Self::ITEM),
            EntityType::FallingBlock => Some(&Self::FALLING_BLOCK),
            EntityType::Tnt => Some(&Self::TNT),
            EntityType::ExperienceOrb => Some(&Self::EXPERIENCE_ORB),
            _ => None,
        }
    }

    #[must_use]
    pub const fn attribute_bases(&self) -> Option<AttributeBases> {
        crate::attribute_bases(self.entity_type)
    }

    #[must_use]
    pub const fn mob(&self) -> Option<&MobData> {
        match &self.life {
            Life::Mob(mob) => Some(mob),
            Life::Living | Life::Lifeless => None,
        }
    }

    #[must_use]
    pub const fn is_living(&self) -> bool {
        matches!(self.life, Life::Living | Life::Mob(_))
    }

    #[must_use]
    pub const fn is_ageable(&self) -> bool {
        is_ageable(self.entity_type)
    }

    #[must_use]
    pub const fn is_tame(&self) -> bool {
        matches!(self.life, Life::Mob(MobData { tame: true, .. }))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct VariantIndices {
    pub variant: Option<u8>,
    pub sound_variant: Option<u8>,
}

impl VariantIndices {
    pub const NONE: Self = Self {
        variant: None,
        sound_variant: None,
    };

    const fn new(variant: u8, sound_variant: u8) -> Self {
        Self {
            variant: Some(variant),
            sound_variant: Some(sound_variant),
        }
    }

    const PIG: Self = Self::new(19, 20);
    const COW: Self = Self::new(18, 19);
    const CHICKEN: Self = Self::new(18, 19);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn of_finds_each_row_of_all() {
        for row in EntityTypeData::ALL {
            assert_eq!(
                EntityTypeData::of(row.entity_type),
                Some(row),
                "{:?}",
                row.entity_type
            );
        }
        let listed = EntityType::ALL
            .iter()
            .filter(|entity_type| EntityTypeData::of(**entity_type).is_some())
            .count();
        assert_eq!(
            listed,
            EntityTypeData::ALL.len(),
            "ALL misses a row of `of`"
        );
    }
}
