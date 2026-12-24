use mcrs_minecraft_dispatch::{Buffered, BufferedDeserializer, BufferedView};
use mcrs_minecraft_item::Text;
use mcrs_minecraft_numeric::lerp;
use mcrs_minecraft_particle::ParticleOptions;
use mcrs_minecraft_registries::Named;
use mcrs_minecraft_trig::wrap_degrees;
use serde::de::{DeserializeOwned, value};
use serde::{Serialize, Serializer};

use crate::attribute_table::{HeapAttribute, PlainAttribute, info};
use crate::color::{self, Form};
use crate::kind::AttributeType;
use crate::mob_spawns::MobSpawnSettings;
use crate::read_error::AttributeReadError;
use crate::value::{
    AmbientParticle, AmbientSounds, BackgroundMusic, BedRule, BedRuleCondition, MoonPhase, TriState,
};
use mcrs_minecraft_environment_key::activity_keys::Activity;
use mcrs_minecraft_environment_key::environment_attribute_keys::EnvironmentAttribute;
use mcrs_minecraft_environment_modifier::{Number, argb, pack_argb, rgb};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PlainValue {
    Boolean(bool),
    TriState(TriState),
    Float(f32),
    Integer(i32),
    Rgb([f32; 3]),
    Argb([f32; 4]),
    MoonPhase(MoonPhase),
    Activity(Activity),
}

#[derive(Debug, Clone, PartialEq)]
pub enum AttributeValue {
    Plain(PlainValue),
    BedRule(BedRule),
    Particle(ParticleOptions<Named>),
    BackgroundMusic(BackgroundMusic),
    AmbientSounds(AmbientSounds),
    MobSpawnSettings(MobSpawnSettings),
    AmbientParticles(Vec<AmbientParticle>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Interpolation {
    Keyframe,
    Weather,
    Spatial,
    PartialTick,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum OnLeave {
    Keep,
    Destroy,
}

fn bed_rule(can_set_spawn: BedRuleCondition, on_leave: OnLeave) -> BedRule {
    BedRule {
        can_sleep: BedRuleCondition::WhenDark,
        can_set_spawn,
        destroy_on_use: false,
        destroy_on_leave: on_leave == OnLeave::Destroy,
        error_message: Some(Text::translate("block.minecraft.bed.no_sleep", Vec::new())),
    }
}

#[must_use]
pub fn default_value(attribute: EnvironmentAttribute) -> AttributeValue {
    match PlainAttribute::try_from(attribute) {
        Ok(plain) => AttributeValue::Plain(default_plain(plain)),
        Err(heap) => default_heap(heap),
    }
}

#[must_use]
pub fn default_plain(attribute: PlainAttribute) -> PlainValue {
    use PlainAttribute::{
        AudioFireflyBushSounds, AudioMusicVolume, GameplayBabyVillagerActivity,
        GameplayBeesStayInHive, GameplayCanPillagerPatrolSpawn, GameplayCanStartRaid,
        GameplayCatWakingUpGiftChance, GameplayCreakingActive,
        GameplayCreatureWorldGenSpawnProbability, GameplayEyeblossomOpen, GameplayFastLava,
        GameplayIncreasedFireBurnout, GameplayMonstersBurn, GameplayNetherPortalSpawnsPiglin,
        GameplayPiglinsZombify, GameplayRespawnAnchorWorks, GameplaySkyLightLevel,
        GameplaySnowGolemMelts, GameplaySurfaceSlimeSpawnChance, GameplayTurtleEggHatchChance,
        GameplayVillagerActivity, GameplayWaterEvaporates, VisualAmbientLightColor,
        VisualBlockLightTint, VisualCloudColor, VisualCloudFogEndDistance, VisualCloudHeight,
        VisualFogColor, VisualFogEndDistance, VisualFogStartDistance, VisualHasSkyOccluder,
        VisualMoonAngle, VisualMoonPhase, VisualNightVisionColor, VisualSkyColor,
        VisualSkyFogEndDistance, VisualSkyLightColor, VisualSkyLightFactor, VisualStarAngle,
        VisualStarBrightness, VisualSunAngle, VisualSunriseSunsetColor, VisualWaterFogColor,
        VisualWaterFogEndDistance, VisualWaterFogStartDistance,
    };
    use PlainValue as P;
    match attribute {
        VisualFogColor | VisualSkyColor | VisualAmbientLightColor => P::Rgb(rgb(0x000000)),
        VisualWaterFogColor => P::Rgb(rgb(0x050533)),
        VisualBlockLightTint => P::Rgb(rgb(0xFFD88C)),
        VisualSkyLightColor => P::Rgb(rgb(0xFFFFFF)),
        VisualNightVisionColor => P::Rgb(rgb(0x999999)),
        VisualSunriseSunsetColor | VisualCloudColor => P::Argb(argb(0x0000_0000)),
        VisualFogStartDistance
        | VisualSunAngle
        | VisualMoonAngle
        | VisualStarAngle
        | VisualStarBrightness
        | GameplaySurfaceSlimeSpawnChance
        | GameplayCatWakingUpGiftChance => P::Float(0.0),
        VisualFogEndDistance => P::Float(1024.0),
        VisualSkyFogEndDistance => P::Float(512.0),
        VisualCloudFogEndDistance => P::Float(2048.0),
        VisualWaterFogStartDistance => P::Float(-8.0),
        VisualWaterFogEndDistance => P::Float(96.0),
        VisualCloudHeight => P::Float(192.33),
        VisualSkyLightFactor | AudioMusicVolume => P::Float(1.0),
        GameplaySkyLightLevel => P::Float(15.0),
        GameplayTurtleEggHatchChance => P::Float(0.002),
        GameplayCreatureWorldGenSpawnProbability => P::Float(0.1),
        VisualMoonPhase => P::MoonPhase(MoonPhase::FullMoon),
        VisualHasSkyOccluder
        | AudioFireflyBushSounds
        | GameplayWaterEvaporates
        | GameplayRespawnAnchorWorks
        | GameplayNetherPortalSpawnsPiglin
        | GameplayFastLava
        | GameplayIncreasedFireBurnout
        | GameplaySnowGolemMelts
        | GameplayCreakingActive
        | GameplayBeesStayInHive
        | GameplayMonstersBurn => P::Boolean(false),
        GameplayCanStartRaid | GameplayPiglinsZombify | GameplayCanPillagerPatrolSpawn => {
            P::Boolean(true)
        }
        GameplayEyeblossomOpen => P::TriState(TriState::Default),
        GameplayVillagerActivity | GameplayBabyVillagerActivity => P::Activity(Activity::Idle),
    }
}

fn default_heap(attribute: HeapAttribute) -> AttributeValue {
    use AttributeValue as V;
    use HeapAttribute::{
        AudioAmbientSounds, AudioBackgroundMusic, GameplayBedRule, GameplayNaturalMobSpawns,
        GameplayStrawBedRule, VisualAmbientParticles, VisualDefaultDripstoneParticle,
    };
    match attribute {
        VisualDefaultDripstoneParticle => V::Particle(ParticleOptions::DrippingDripstoneWater),
        VisualAmbientParticles => V::AmbientParticles(Vec::new()),
        AudioBackgroundMusic => V::BackgroundMusic(BackgroundMusic::default()),
        AudioAmbientSounds => V::AmbientSounds(AmbientSounds::default()),
        GameplayBedRule => V::BedRule(bed_rule(BedRuleCondition::Always, OnLeave::Keep)),
        GameplayStrawBedRule => V::BedRule(bed_rule(BedRuleCondition::Never, OnLeave::Destroy)),
        GameplayNaturalMobSpawns => V::MobSpawnSettings(MobSpawnSettings::default()),
    }
}

fn decode<T: DeserializeOwned>(source: BufferedView<'_>) -> Result<T, AttributeReadError> {
    let buffered = source.value().clone();
    let buffered = if source.is_human_readable() {
        narrow_numbers(buffered)
    } else {
        buffered
    };
    T::deserialize(BufferedDeserializer::<value::Error>::new(buffered, false))
        .map_err(|error| AttributeReadError::Decode(error.to_string()))
}

fn narrow_numbers(buffered: Buffered) -> Buffered {
    match buffered {
        Buffered::U64(number) => i64::try_from(number).map_or(buffered, Buffered::I64),
        Buffered::F64(number) => BufferedView::text(&Buffered::F64(number))
            .integer()
            .map_or(Buffered::F64(number), Buffered::I64),
        Buffered::Seq(items) => Buffered::Seq(items.into_iter().map(narrow_numbers).collect()),
        Buffered::Map(entries) => Buffered::Map(
            entries
                .into_iter()
                .map(|(key, entry)| (key, narrow_numbers(entry)))
                .collect(),
        ),
        other => other,
    }
}

fn boolean(source: BufferedView<'_>, form: Form) -> Result<bool, AttributeReadError> {
    let read = match form {
        Form::File => color::byte_flag(source),
        Form::Network => color::number(source).map(Number::boolean),
    };
    read.ok_or(AttributeReadError::Expected("a boolean"))
}

pub fn read_float(source: BufferedView<'_>) -> Result<f32, AttributeReadError> {
    color::number(source)
        .map(Number::float)
        .ok_or(AttributeReadError::Expected("a number"))
}

fn read_integer(source: BufferedView<'_>, form: Form) -> Result<i32, AttributeReadError> {
    let read = match form {
        Form::File => source.integer().and_then(|value| i32::try_from(value).ok()),
        Form::Network => color::number(source).map(Number::integer),
    };
    read.ok_or(AttributeReadError::Expected("an int"))
}

fn tri_state(source: BufferedView<'_>) -> Result<TriState, AttributeReadError> {
    let read = match source.as_str() {
        Some("default") => Some(TriState::Default),
        Some("true") => Some(TriState::True),
        Some("false") => Some(TriState::False),
        Some(_) => None,
        None => color::byte_flag(source).map(|flag| {
            if flag {
                TriState::True
            } else {
                TriState::False
            }
        }),
    };
    read.ok_or(AttributeReadError::Expected("a boolean or `default`"))
}

impl AttributeValue {
    pub fn read(
        kind: AttributeType,
        source: BufferedView<'_>,
    ) -> Result<AttributeValue, AttributeReadError> {
        Self::read_in(kind, source, Form::File)
    }

    pub fn read_network(
        kind: AttributeType,
        source: BufferedView<'_>,
    ) -> Result<AttributeValue, AttributeReadError> {
        Self::read_in(kind, source, Form::Network)
    }

    pub(crate) fn read_in(
        kind: AttributeType,
        source: BufferedView<'_>,
        form: Form,
    ) -> Result<AttributeValue, AttributeReadError> {
        use AttributeType as T;
        use PlainValue as P;
        Ok(match kind {
            T::Boolean => AttributeValue::Plain(P::Boolean(boolean(source, form)?)),
            T::TriState => AttributeValue::Plain(P::TriState(tri_state(source)?)),
            T::Float | T::AngleDegrees => AttributeValue::Plain(P::Float(read_float(source)?)),
            T::Integer => AttributeValue::Plain(P::Integer(read_integer(source, form)?)),
            T::RgbColor => AttributeValue::Plain(P::Rgb(color::read_rgb(source, form)?)),
            T::ArgbColor => AttributeValue::Plain(P::Argb(color::read_argb(source, form)?)),
            T::MoonPhase => AttributeValue::Plain(P::MoonPhase(decode(source)?)),
            T::Activity => AttributeValue::Plain(P::Activity(decode(source)?)),
            T::BedRule => AttributeValue::BedRule(decode(source)?),
            T::Particle => AttributeValue::Particle(decode(source)?),
            T::BackgroundMusic => AttributeValue::BackgroundMusic(decode(source)?),
            T::AmbientSounds => AttributeValue::AmbientSounds(decode(source)?),
            T::MobSpawnSettings => AttributeValue::MobSpawnSettings(decode(source)?),
            T::AmbientParticles => AttributeValue::AmbientParticles(decode(source)?),
        })
    }

    #[must_use]
    pub fn as_float(&self) -> Option<f32> {
        match self {
            AttributeValue::Plain(PlainValue::Float(value)) => Some(*value),
            _ => None,
        }
    }

    #[must_use]
    pub fn as_boolean(&self) -> Option<bool> {
        match self {
            AttributeValue::Plain(PlainValue::Boolean(value)) => Some(*value),
            _ => None,
        }
    }

    #[must_use]
    pub fn as_rgb(&self) -> Option<[f32; 3]> {
        match self {
            AttributeValue::Plain(PlainValue::Rgb(value)) => Some(*value),
            _ => None,
        }
    }

    #[must_use]
    pub(crate) fn plain(&self) -> Option<PlainValue> {
        match self {
            AttributeValue::Plain(value) => Some(*value),
            _ => None,
        }
    }

    #[must_use]
    pub fn packed_argb(&self) -> Option<u32> {
        self.plain().and_then(PlainValue::packed_argb)
    }

    #[must_use]
    pub fn sanitized(self, attribute: EnvironmentAttribute) -> AttributeValue {
        match self {
            AttributeValue::Plain(value) => AttributeValue::Plain(value.sanitized(attribute)),
            value => value,
        }
    }

    #[must_use]
    pub fn interpolate(
        kind: AttributeType,
        place: Interpolation,
        t: f32,
        from: &AttributeValue,
        to: &AttributeValue,
    ) -> AttributeValue {
        use AttributeValue as V;
        match (from, to) {
            (V::Plain(a), V::Plain(b)) => V::Plain(PlainValue::interpolate(kind, place, t, *a, *b)),
            (V::AmbientParticles(a), V::AmbientParticles(b)) => cross_fade(t, a, b),
            _ if t >= place.threshold() => to.clone(),
            _ => from.clone(),
        }
    }
}

impl From<PlainValue> for AttributeValue {
    fn from(value: PlainValue) -> Self {
        AttributeValue::Plain(value)
    }
}

impl Interpolation {
    fn threshold(self) -> f32 {
        match self {
            Interpolation::Keyframe => 1.0,
            Interpolation::Spatial => 0.5,
            Interpolation::Weather | Interpolation::PartialTick => 0.0,
        }
    }
}

impl PlainValue {
    #[must_use]
    pub(crate) fn packed_argb(self) -> Option<u32> {
        match self {
            PlainValue::Rgb([red, green, blue]) => Some(pack_argb([red, green, blue, 1.0])),
            PlainValue::Argb(channels) => Some(pack_argb(channels)),
            _ => None,
        }
    }

    #[must_use]
    pub fn sanitized(self, attribute: EnvironmentAttribute) -> PlainValue {
        match (self, info(attribute).range) {
            (PlainValue::Float(value), Some(range)) => PlainValue::Float(range.clamp(value)),
            (value, _) => value,
        }
    }

    #[must_use]
    pub fn interpolate(
        kind: AttributeType,
        place: Interpolation,
        t: f32,
        from: PlainValue,
        to: PlainValue,
    ) -> PlainValue {
        use PlainValue as P;
        match (from, to) {
            (P::Float(a), P::Float(b)) => match (kind, place) {
                (AttributeType::AngleDegrees, Interpolation::PartialTick) => {
                    P::Float(degrees(t, a, b))
                }
                _ => P::Float(lerp(t, a, b)),
            },
            (P::Integer(a), P::Integer(b)) => P::Integer(lerp_i32(t, a, b)),
            (P::Rgb(a), P::Rgb(b)) => P::Rgb(channels(t, a, b)),
            (P::Argb(a), P::Argb(b)) => P::Argb(channels(t, a, b)),
            _ if t >= place.threshold() => to,
            _ => from,
        }
    }
}

pub(crate) fn channels<const N: usize>(t: f32, a: [f32; N], b: [f32; N]) -> [f32; N] {
    let mut out = a;
    for (slot, target) in out.iter_mut().zip(b) {
        *slot = lerp(t, *slot, target);
    }
    out
}

pub(crate) fn lerp_i32(factor: f32, start: i32, end: i32) -> i32 {
    let product = factor * end.wrapping_sub(start) as f32;
    start.wrapping_add(product.floor() as i32)
}

fn degrees(t: f32, a: f32, b: f32) -> f32 {
    let delta = wrap_degrees(b - a);
    if delta.abs() >= 90.0 {
        b
    } else {
        a + t * delta
    }
}

fn cross_fade(t: f32, a: &[AmbientParticle], b: &[AmbientParticle]) -> AttributeValue {
    let faded = if t == 0.0 {
        a.to_vec()
    } else if t == 1.0 {
        b.to_vec()
    } else {
        let scaled = |particles: &[AmbientParticle], factor: f32| {
            particles
                .iter()
                .map(|particle| AmbientParticle {
                    particle: particle.particle.clone(),
                    probability: particle.probability * factor,
                })
                .collect::<Vec<_>>()
        };
        let mut out = scaled(a, 1.0 - t);
        out.extend(scaled(b, t));
        out
    };
    AttributeValue::AmbientParticles(faded)
}

impl Serialize for PlainValue {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            PlainValue::Boolean(value) => serializer.serialize_bool(*value),
            PlainValue::TriState(value) => value.serialize(serializer),
            PlainValue::Float(value) => serializer.serialize_f32(*value),
            PlainValue::Integer(value) => serializer.serialize_i32(*value),
            PlainValue::Rgb(value) => serializer.serialize_str(&color::rgb_hex(*value)),
            PlainValue::Argb(value) => serializer.serialize_str(&color::argb_hex(*value)),
            PlainValue::MoonPhase(value) => value.serialize(serializer),
            PlainValue::Activity(value) => value.serialize(serializer),
        }
    }
}

impl Serialize for AttributeValue {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            AttributeValue::Plain(value) => value.serialize(serializer),
            AttributeValue::BedRule(value) => value.serialize(serializer),
            AttributeValue::Particle(value) => value.serialize(serializer),
            AttributeValue::BackgroundMusic(value) => value.serialize(serializer),
            AttributeValue::AmbientSounds(value) => value.serialize(serializer),
            AttributeValue::MobSpawnSettings(value) => value.serialize(serializer),
            AttributeValue::AmbientParticles(value) => value.serialize(serializer),
        }
    }
}

#[cfg(test)]
mod tests {
    use mcrs_minecraft_fixtures::fixture;
    use serde::Deserialize;

    use super::*;

    #[derive(Deserialize)]
    struct Artefact {
        lerp_int: Vec<[String; 4]>,
    }

    #[test]
    fn integer_interpolation_matches_the_artefact() {
        let artefact: Artefact = serde_json::from_str(&fixture("numeric").text()).unwrap();
        assert!(
            !artefact.lerp_int.is_empty(),
            "the section lerp_int has rows"
        );
        for [factor, start, end, expected] in &artefact.lerp_int {
            let factor = f32::from_bits(u32::from_str_radix(factor, 16).unwrap());
            let [start, end, expected] = [start, end, expected].map(|text| text.parse().unwrap());
            assert_eq!(
                lerp_i32(factor, start, end),
                expected,
                "{factor} {start} {end}"
            );
        }
    }

    #[test]
    fn the_plain_attributes_are_those_with_a_plain_default() {
        for attribute in EnvironmentAttribute::ALL {
            assert_eq!(
                matches!(default_value(*attribute), AttributeValue::Plain(_)),
                PlainAttribute::try_from(*attribute).is_ok(),
                "{attribute:?}"
            );
        }
    }
}
