use alloc::vec;
use alloc::vec::Vec;

use mcrs_minecraft_environment_attribute::{AttributeValue, Music, default_value};
use mcrs_minecraft_environment_key::environment_attribute_keys::EnvironmentAttribute;
use mcrs_minecraft_environment_modifier::{end_fog_773, pack_rgb};
use mcrs_minecraft_nbt_serde::to_nbt_tag;
use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol_translation_core::TranslateError;

use crate::climate::{ATTRIBUTES, Climate, Layers, rgb_value};

pub(crate) const READ: [EnvironmentAttribute; 8] = [
    EnvironmentAttribute::VisualFogColor,
    EnvironmentAttribute::VisualSkyColor,
    EnvironmentAttribute::VisualWaterFogColor,
    EnvironmentAttribute::VisualWaterFogEndDistance,
    EnvironmentAttribute::VisualAmbientParticles,
    EnvironmentAttribute::AudioAmbientSounds,
    EnvironmentAttribute::AudioBackgroundMusic,
    EnvironmentAttribute::AudioMusicVolume,
];

const EFFECTS: &str = "effects";
const KEPT_COLORS: [&str; 4] = [
    "water_color",
    "foliage_color",
    "dry_foliage_color",
    "grass_color",
];
const OPTIONS: &str = "options";
const PROBABILITY: &str = "probability";
const DATA: &str = "data";
const WEIGHT: &str = "weight";
const REPLACE_CURRENT_MUSIC: &str = "replace_current_music";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct BiomeTags {
    pub(crate) closer_water_fog: bool,
    pub(crate) underwater_music: bool,
}

fn music_entries(default: Option<&Music>) -> Result<Vec<NbtTag>, TranslateError> {
    let Some(default) = default else {
        return Ok(vec![]);
    };
    let NbtTag::Compound(mut data) = tag(default)? else {
        return Err(TranslateError::Unsupported);
    };
    if data.get(REPLACE_CURRENT_MUSIC).is_none() {
        data.put_false(REPLACE_CURRENT_MUSIC);
    }
    let mut entry = NbtCompound::new();
    entry.put_component(DATA, data);
    entry.put_int(WEIGHT, 1);
    Ok(vec![NbtTag::Compound(entry)])
}

pub(crate) fn down(
    climate: Option<&Climate>,
    body: &mut NbtTag,
) -> Result<(u64, BiomeTags), TranslateError> {
    let NbtTag::Compound(root) = body else {
        return Ok((0, BiomeTags::default()));
    };
    let mut attributes = None;
    root.child_tags.retain_mut(|(name, value)| {
        if name != ATTRIBUTES {
            return true;
        }
        attributes = Some(core::mem::replace(value, NbtTag::End));
        false
    });
    let attributes = attributes.as_ref().and_then(NbtTag::extract_compound);
    let layers = Layers {
        dimension: climate.and_then(|climate| climate.attributes.as_ref()),
        biome: attributes,
    };
    let mut fog = pack_rgb(layers.rgb(EnvironmentAttribute::VisualFogColor)?);
    if climate.is_some_and(|climate| climate.end_sky) {
        fog = end_fog_773(fog);
    }
    let AttributeValue::BackgroundMusic(music) =
        layers.value(EnvironmentAttribute::AudioBackgroundMusic)?
    else {
        return Err(TranslateError::Unsupported);
    };
    let water_fog_end = EnvironmentAttribute::VisualWaterFogEndDistance;
    let tags = BiomeTags {
        closer_water_fog: Some(layers.float(water_fog_end)?)
            < default_value(water_fog_end).as_float(),
        underwater_music: music.underwater.is_some(),
    };
    let mut effects = match root.get_compound(EFFECTS) {
        Some(effects) => effects.clone(),
        None => NbtCompound::new(),
    };
    for (name, value) in &mut effects.child_tags {
        if KEPT_COLORS.contains(&name.as_str())
            && let Some(rgb) = rgb_value(value)
        {
            *value = NbtTag::Int(int(pack_rgb(rgb)));
        }
    }
    effects.put_int("fog_color", int(fog));
    effects.put_int(
        "sky_color",
        int(pack_rgb(layers.rgb(EnvironmentAttribute::VisualSkyColor)?)),
    );
    effects.put_int(
        "water_fog_color",
        int(pack_rgb(
            layers.rgb(EnvironmentAttribute::VisualWaterFogColor)?,
        )),
    );
    if let AttributeValue::AmbientParticles(particles) =
        layers.value(EnvironmentAttribute::VisualAmbientParticles)?
        && let Some(first) = particles.first()
    {
        let mut particle = NbtCompound::new();
        particle.put(OPTIONS, tag(&first.particle)?);
        particle.put(PROBABILITY, NbtTag::Float(first.probability));
        effects.put_component("particle", particle);
    }
    if let AttributeValue::AmbientSounds(sounds) =
        layers.value(EnvironmentAttribute::AudioAmbientSounds)?
    {
        if let Some(ambient) = &sounds.loop_sound {
            effects.put("ambient_sound", tag(ambient)?);
        }
        if let Some(mood) = &sounds.mood {
            effects.put("mood_sound", tag(mood)?);
        }
        if let Some(addition) = sounds.additions.0.first() {
            effects.put("additions_sound", tag(addition)?);
        }
    }
    let entries = music_entries(music.default.as_ref())?;
    effects.put_list("music", entries);
    effects.put_float(
        "music_volume",
        layers.float(EnvironmentAttribute::AudioMusicVolume)?,
    );
    let pruned = attributes.map_or(0, |map| {
        map.child_tags
            .iter()
            .filter(|(attribute, _)| {
                !EnvironmentAttribute::read(attribute).is_some_and(|read| READ.contains(&read))
            })
            .count()
    });
    root.put_component(EFFECTS, effects);
    Ok((u64::try_from(pruned).unwrap_or(u64::MAX), tags))
}

fn tag<T: serde::Serialize>(value: &T) -> Result<NbtTag, TranslateError> {
    to_nbt_tag(value).map_err(|_| TranslateError::Unsupported)
}

fn int(rgb: u32) -> i32 {
    i32::try_from(rgb).unwrap_or_default()
}
