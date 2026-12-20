use alloc::vec;

use mcrs_minecraft_environment_modifier::{Bounds, pack_rgb};
use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol_translation_core::TranslateError;

use crate::climate::{
    ATTRIBUTES, Climate, ColorAttribute, FloatAttribute, Layers, Shape, WholeAttribute, rgb_value,
};

const FOG_COLOR: ColorAttribute = ColorAttribute {
    key: "minecraft:visual/fog_color",
    default: 0,
};
const SKY_COLOR: ColorAttribute = ColorAttribute {
    key: "minecraft:visual/sky_color",
    default: 0,
};
const WATER_FOG_COLOR: ColorAttribute = ColorAttribute {
    key: "minecraft:visual/water_fog_color",
    default: 0x0005_0533,
};
const WATER_FOG_END_DISTANCE: FloatAttribute = FloatAttribute {
    key: "minecraft:visual/water_fog_end_distance",
    default: 96.0,
    range: Some(Bounds::NON_NEGATIVE),
};
const AMBIENT_PARTICLES: &str = "minecraft:visual/ambient_particles";
const AMBIENT_SOUNDS: WholeAttribute = WholeAttribute {
    key: "minecraft:audio/ambient_sounds",
    shape: Shape::AmbientSounds,
};
const BACKGROUND_MUSIC: WholeAttribute = WholeAttribute {
    key: "minecraft:audio/background_music",
    shape: Shape::BackgroundMusic,
};
const MUSIC_VOLUME: FloatAttribute = FloatAttribute {
    key: "minecraft:audio/music_volume",
    default: 1.0,
    range: Some(Bounds::UNIT),
};

pub(crate) const READ: [&str; 8] = [
    FOG_COLOR.key,
    SKY_COLOR.key,
    WATER_FOG_COLOR.key,
    WATER_FOG_END_DISTANCE.key,
    AMBIENT_PARTICLES,
    AMBIENT_SOUNDS.key,
    BACKGROUND_MUSIC.key,
    MUSIC_VOLUME.key,
];

const END_FOG_FACTOR: f32 = 0.15;
const CHANNEL_MAX: u32 = 255;

const EFFECTS: &str = "effects";
const KEPT_COLORS: [&str; 4] = [
    "water_color",
    "foliage_color",
    "dry_foliage_color",
    "grass_color",
];
const PARTICLE: &str = "particle";
const PROBABILITY: &str = "probability";
const OPTIONS: &str = "options";
const LOOP: &str = "loop";
const MOOD: &str = "mood";
const ADDITIONS: &str = "additions";
const DEFAULT: &str = "default";
const UNDERWATER: &str = "underwater";
const DATA: &str = "data";
const WEIGHT: &str = "weight";
const REPLACE_CURRENT_MUSIC: &str = "replace_current_music";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct BiomeTags {
    pub(crate) closer_water_fog: bool,
    pub(crate) underwater_music: bool,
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
    let mut fog = pack_rgb(layers.rgb(FOG_COLOR)?);
    if climate.is_some_and(|climate| climate.end_sky) {
        fog = end_fog(fog);
    }
    let music = layers.whole(BACKGROUND_MUSIC)?;
    let tags = BiomeTags {
        closer_water_fog: layers.float(WATER_FOG_END_DISTANCE)? < WATER_FOG_END_DISTANCE.default,
        underwater_music: music.is_some_and(|music| music.get(UNDERWATER).is_some()),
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
    effects.put_int("sky_color", int(pack_rgb(layers.rgb(SKY_COLOR)?)));
    effects.put_int(
        "water_fog_color",
        int(pack_rgb(layers.rgb(WATER_FOG_COLOR)?)),
    );
    if let Some(NbtTag::Compound(first)) = layers.particles(AMBIENT_PARTICLES)?.first() {
        let mut particle = NbtCompound::new();
        if let Some(options) = first.get(PARTICLE) {
            particle.put(OPTIONS, options.clone());
        }
        if let Some(probability) = first.get(PROBABILITY) {
            particle.put(PROBABILITY, probability.clone());
        }
        effects.put_component("particle", particle);
    }
    if let Some(sounds) = layers.whole(AMBIENT_SOUNDS)? {
        if let Some(ambient) = sounds.get(LOOP) {
            effects.put("ambient_sound", ambient.clone());
        }
        if let Some(mood) = sounds.get(MOOD) {
            effects.put("mood_sound", mood.clone());
        }
        let addition = match sounds.get(ADDITIONS) {
            Some(NbtTag::List(additions)) => additions.first(),
            other => other,
        };
        if let Some(addition) = addition {
            effects.put("additions_sound", addition.clone());
        }
    }
    let entries = match music.and_then(|music| music.get(DEFAULT)) {
        Some(NbtTag::Compound(default)) => {
            let mut data = default.clone();
            if data.get(REPLACE_CURRENT_MUSIC).is_none() {
                data.put_false(REPLACE_CURRENT_MUSIC);
            }
            let mut entry = NbtCompound::new();
            entry.put_component(DATA, data);
            entry.put_int(WEIGHT, 1);
            vec![NbtTag::Compound(entry)]
        }
        _ => vec![],
    };
    effects.put_list("music", entries);
    effects.put_float("music_volume", layers.float(MUSIC_VOLUME)?);
    let pruned = attributes.map_or(0, |map| {
        map.child_tags
            .iter()
            .filter(|(attribute, _)| !READ.contains(&attribute.as_str()))
            .count()
    });
    root.put_component(EFFECTS, effects);
    Ok((u64::try_from(pruned).unwrap_or(u64::MAX), tags))
}

fn end_fog(rgb: u32) -> u32 {
    [16u32, 8, 0].iter().fold(0, |packed, shift| {
        let channel = (rgb >> shift) & CHANNEL_MAX;
        let divided = (channel as f32 / END_FOG_FACTOR + 0.5) as u32;
        packed | (divided.min(CHANNEL_MAX) << shift)
    })
}

fn int(rgb: u32) -> i32 {
    i32::try_from(rgb).unwrap_or_default()
}
