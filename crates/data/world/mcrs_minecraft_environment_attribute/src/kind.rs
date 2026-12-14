use mcrs_minecraft_environment_key::environment_attribute_keys::EnvironmentAttribute;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AttributeType {
    Boolean,
    TriState,
    Float,
    AngleDegrees,
    Integer,
    RgbColor,
    ArgbColor,
    MoonPhase,
    Activity,
    BedRule,
    Particle,
    BackgroundMusic,
    AmbientSounds,
    MobSpawnSettings,
    AmbientParticles,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bounds {
    pub min: f32,
    pub max: f32,
}

impl Bounds {
    const UNIT: Bounds = Bounds { min: 0.0, max: 1.0 };
    const NON_NEGATIVE: Bounds = Bounds {
        min: 0.0,
        max: f32::INFINITY,
    };

    #[must_use]
    pub fn contains(self, value: f32) -> bool {
        self.min <= value && value <= self.max
    }

    #[must_use]
    pub fn clamp(self, value: f32) -> f32 {
        if value < self.min {
            self.min
        } else if value > self.max {
            self.max
        } else {
            value
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AttributeInfo {
    pub kind: AttributeType,
    pub range: Option<Bounds>,
    pub syncable: bool,
    pub positional: bool,
    pub spatially_interpolated: bool,
}

#[derive(Clone, Copy)]
enum Scope {
    ServerOnly,
    Global,
    Positional,
    Blended,
}

const fn row(kind: AttributeType, range: Option<Bounds>, scope: Scope) -> AttributeInfo {
    AttributeInfo {
        kind,
        range,
        syncable: !matches!(scope, Scope::ServerOnly),
        positional: !matches!(scope, Scope::Global),
        spatially_interpolated: matches!(scope, Scope::Blended),
    }
}

#[must_use]
pub const fn info(attribute: EnvironmentAttribute) -> AttributeInfo {
    use AttributeType as T;
    use EnvironmentAttribute::{
        AudioAmbientSounds, AudioBackgroundMusic, AudioFireflyBushSounds, AudioMusicVolume,
        GameplayBabyVillagerActivity, GameplayBedRule, GameplayBeesStayInHive,
        GameplayCanPillagerPatrolSpawn, GameplayCanStartRaid, GameplayCatWakingUpGiftChance,
        GameplayCreakingActive, GameplayCreatureWorldGenSpawnProbability, GameplayEyeblossomOpen,
        GameplayFastLava, GameplayIncreasedFireBurnout, GameplayMonstersBurn,
        GameplayNaturalMobSpawns, GameplayNetherPortalSpawnsPiglin, GameplayPiglinsZombify,
        GameplayRespawnAnchorWorks, GameplaySkyLightLevel, GameplaySnowGolemMelts,
        GameplayStrawBedRule, GameplaySurfaceSlimeSpawnChance, GameplayTurtleEggHatchChance,
        GameplayVillagerActivity, GameplayWaterEvaporates, VisualAmbientLightColor,
        VisualAmbientParticles, VisualBlockLightTint, VisualCloudColor, VisualCloudFogEndDistance,
        VisualCloudHeight, VisualDefaultDripstoneParticle, VisualFogColor, VisualFogEndDistance,
        VisualFogStartDistance, VisualHasSkyOccluder, VisualMoonAngle, VisualMoonPhase,
        VisualNightVisionColor, VisualSkyColor, VisualSkyFogEndDistance, VisualSkyLightColor,
        VisualSkyLightFactor, VisualStarAngle, VisualStarBrightness, VisualSunAngle,
        VisualSunriseSunsetColor, VisualWaterFogColor, VisualWaterFogEndDistance,
        VisualWaterFogStartDistance,
    };
    const ANY: Option<Bounds> = None;
    const UNIT: Option<Bounds> = Some(Bounds::UNIT);
    const NON_NEGATIVE: Option<Bounds> = Some(Bounds::NON_NEGATIVE);
    match attribute {
        VisualFogColor
        | VisualWaterFogColor
        | VisualSkyColor
        | VisualBlockLightTint
        | VisualSkyLightColor
        | VisualNightVisionColor
        | VisualAmbientLightColor => row(T::RgbColor, ANY, Scope::Blended),
        VisualSunriseSunsetColor | VisualCloudColor => row(T::ArgbColor, ANY, Scope::Blended),
        VisualFogStartDistance | VisualWaterFogStartDistance | VisualCloudHeight => {
            row(T::Float, ANY, Scope::Blended)
        }
        VisualFogEndDistance
        | VisualSkyFogEndDistance
        | VisualCloudFogEndDistance
        | VisualWaterFogEndDistance => row(T::Float, NON_NEGATIVE, Scope::Blended),
        VisualSunAngle | VisualMoonAngle | VisualStarAngle => {
            row(T::AngleDegrees, ANY, Scope::Blended)
        }
        VisualMoonPhase => row(T::MoonPhase, ANY, Scope::Positional),
        VisualStarBrightness | VisualSkyLightFactor => row(T::Float, UNIT, Scope::Blended),
        VisualHasSkyOccluder
        | AudioFireflyBushSounds
        | GameplayWaterEvaporates
        | GameplayPiglinsZombify
        | GameplayCreakingActive => row(T::Boolean, ANY, Scope::Positional),
        VisualDefaultDripstoneParticle => row(T::Particle, ANY, Scope::Positional),
        VisualAmbientParticles => row(T::AmbientParticles, ANY, Scope::Positional),
        AudioBackgroundMusic => row(T::BackgroundMusic, ANY, Scope::Positional),
        AudioMusicVolume => row(T::Float, UNIT, Scope::Positional),
        AudioAmbientSounds => row(T::AmbientSounds, ANY, Scope::Positional),
        GameplaySkyLightLevel => row(
            T::Float,
            Some(Bounds {
                min: 0.0,
                max: 15.0,
            }),
            Scope::Global,
        ),
        GameplayFastLava => row(T::Boolean, ANY, Scope::Global),
        GameplayCanStartRaid
        | GameplayRespawnAnchorWorks
        | GameplayNetherPortalSpawnsPiglin
        | GameplayIncreasedFireBurnout
        | GameplaySnowGolemMelts
        | GameplayBeesStayInHive
        | GameplayMonstersBurn
        | GameplayCanPillagerPatrolSpawn => row(T::Boolean, ANY, Scope::ServerOnly),
        GameplayBedRule | GameplayStrawBedRule => row(T::BedRule, ANY, Scope::ServerOnly),
        GameplayEyeblossomOpen => row(T::TriState, ANY, Scope::ServerOnly),
        GameplayTurtleEggHatchChance
        | GameplaySurfaceSlimeSpawnChance
        | GameplayCatWakingUpGiftChance => row(T::Float, UNIT, Scope::ServerOnly),
        GameplayNaturalMobSpawns => row(T::MobSpawnSettings, ANY, Scope::ServerOnly),
        GameplayCreatureWorldGenSpawnProbability => row(
            T::Float,
            Some(Bounds {
                min: 0.0,
                max: 0.9999999,
            }),
            Scope::ServerOnly,
        ),
        GameplayVillagerActivity | GameplayBabyVillagerActivity => {
            row(T::Activity, ANY, Scope::ServerOnly)
        }
    }
}

#[must_use]
pub fn is_syncable(id: &str) -> bool {
    EnvironmentAttribute::read(id).is_some_and(|attribute| info(attribute).syncable)
}
