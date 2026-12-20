use alloc::string::{String, ToString};
use alloc::vec::Vec;

use mcrs_minecraft_environment_modifier::{
    Bounds, Number, Operation, argb, float_alpha_blend, hex_argb, hex_rgb, rgb, rgb_alpha_blend,
    rgb_blend_to_gray,
};
use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol_translation_core::TranslateError;

pub(crate) const ATTRIBUTES: &str = "attributes";
pub(crate) const SKYBOX: &str = "skybox";
pub(crate) const SKYBOX_END: &str = "end";
const MODIFIER: &str = "modifier";
const ARGUMENT: &str = "argument";
const VALUE: &str = "value";
const ALPHA: &str = "alpha";
const BRIGHTNESS: &str = "brightness";
const FACTOR: &str = "factor";
const PARTICLE: &str = "particle";
const PROBABILITY: &str = "probability";
const SOUND: &str = "sound";
const SOUND_ID: &str = "sound_id";
const MUSIC_SITUATIONS: [&str; 3] = ["default", "creative", "underwater"];
const MUSIC_DELAYS: [&str; 2] = ["min_delay", "max_delay"];
const REPLACE_CURRENT_MUSIC: &str = "replace_current_music";
const LOOP: &str = "loop";
const MOOD: &str = "mood";
const MOOD_NUMBERS: [&str; 3] = ["tick_delay", "block_search_extent", "offset"];
const ADDITIONS: &str = "additions";
const TICK_CHANCE: &str = "tick_chance";
const BED_CONDITIONS: [&str; 2] = ["can_sleep", "can_set_spawn"];
const BED_CONDITION_VALUES: [&str; 3] = ["always", "when_dark", "never"];
const EXPLODES: &str = "explodes";
const UNTRANSLATABLE: TranslateError = TranslateError::Unsupported;

pub(crate) struct Climate {
    pub(crate) key: String,
    pub(crate) attributes: Option<NbtCompound>,
    pub(crate) end_sky: bool,
}

impl Climate {
    pub(crate) fn of(key: &str, body: &NbtTag) -> Self {
        let root = body.extract_compound();
        Self {
            key: key.to_string(),
            attributes: root.and_then(|root| root.get_compound(ATTRIBUTES)).cloned(),
            end_sky: root.and_then(|root| root.get_string(SKYBOX)) == Some(SKYBOX_END),
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct BooleanAttribute {
    pub(crate) key: &'static str,
    pub(crate) default: bool,
}

#[derive(Clone, Copy)]
pub(crate) struct FloatAttribute {
    pub(crate) key: &'static str,
    pub(crate) default: f32,
    pub(crate) range: Option<Bounds>,
}

#[derive(Clone, Copy)]
pub(crate) struct ColorAttribute {
    pub(crate) key: &'static str,
    pub(crate) default: u32,
}

#[derive(Clone, Copy)]
pub(crate) struct WholeAttribute {
    pub(crate) key: &'static str,
    pub(crate) shape: Shape,
}

#[derive(Clone, Copy)]
pub(crate) enum Shape {
    BedRule,
    AmbientSounds,
    BackgroundMusic,
}

#[derive(Clone, Copy)]
pub(crate) struct Layers<'a> {
    pub(crate) dimension: Option<&'a NbtCompound>,
    pub(crate) biome: Option<&'a NbtCompound>,
}

impl<'a> Layers<'a> {
    fn entries(self, attribute: &str) -> impl Iterator<Item = &'a NbtTag> {
        [self.dimension, self.biome]
            .into_iter()
            .flatten()
            .filter_map(move |map| map.get(attribute))
    }

    pub(crate) fn float(self, attribute: FloatAttribute) -> Result<f32, TranslateError> {
        let checked = |value: f32| match attribute.range {
            Some(range) if !range.contains(value) => Err(UNTRANSLATABLE),
            _ => Ok(value),
        };
        let mut value = attribute.default;
        for entry in self.entries(attribute.key) {
            value = match number(entry) {
                Some(number) => checked(number.float())?,
                None => match modifier(entry)? {
                    (Operation::Override, argument) => checked(float(argument)?)?,
                    (Operation::AlphaBlend, argument) => {
                        let (blend, alpha) = float_blend(argument)?;
                        float_alpha_blend(value, blend, alpha)
                    }
                    (operation, argument) => operation
                        .float(value, float(argument)?)
                        .ok_or(UNTRANSLATABLE)?,
                },
            };
        }
        Ok(attribute.range.map_or(value, |range| range.clamp(value)))
    }

    pub(crate) fn boolean(self, attribute: BooleanAttribute) -> Result<bool, TranslateError> {
        let mut value = attribute.default;
        for entry in self.entries(attribute.key) {
            value = match number(entry) {
                Some(number) => number.boolean(),
                None => match modifier(entry)? {
                    (Operation::Override, argument) => boolean(argument)?,
                    (operation, argument) => operation
                        .boolean(value, boolean(argument)?)
                        .ok_or(UNTRANSLATABLE)?,
                },
            };
        }
        Ok(value)
    }

    pub(crate) fn rgb(self, attribute: ColorAttribute) -> Result<[f32; 3], TranslateError> {
        let mut value = rgb(attribute.default);
        for entry in self.entries(attribute.key) {
            value = match rgb_value(entry) {
                Some(color) => color,
                None => match modifier(entry)? {
                    (Operation::Override, argument) => rgb_value(argument).ok_or(UNTRANSLATABLE)?,
                    (Operation::AlphaBlend, argument) => {
                        rgb_alpha_blend(value, argb_value(argument).ok_or(UNTRANSLATABLE)?)
                    }
                    (Operation::BlendToGray, argument) => {
                        let NbtTag::Compound(gray) = argument else {
                            return Err(UNTRANSLATABLE);
                        };
                        let brightness = unit(gray.get(BRIGHTNESS))?;
                        let factor = unit(gray.get(FACTOR))?;
                        rgb_blend_to_gray(value, brightness, factor)
                    }
                    (operation, argument) => operation
                        .rgb(value, rgb_value(argument).ok_or(UNTRANSLATABLE)?)
                        .ok_or(UNTRANSLATABLE)?,
                },
            };
        }
        Ok(value)
    }

    pub(crate) fn particles(self, attribute: &str) -> Result<Vec<NbtTag>, TranslateError> {
        let mut value = Vec::new();
        for entry in self.entries(attribute) {
            match particles(entry) {
                Some(particles) => value = particles.to_vec(),
                None => match modifier(entry)? {
                    (Operation::Override, argument) => {
                        value = particles(argument).ok_or(UNTRANSLATABLE)?.to_vec();
                    }
                    (Operation::Append, argument) => {
                        value.extend_from_slice(particles(argument).ok_or(UNTRANSLATABLE)?);
                    }
                    _ => return Err(UNTRANSLATABLE),
                },
            }
        }
        Ok(value)
    }

    pub(crate) fn whole(
        self,
        attribute: WholeAttribute,
    ) -> Result<Option<&'a NbtCompound>, TranslateError> {
        let mut value = None;
        for entry in self.entries(attribute.key) {
            value = match whole(attribute.shape, entry) {
                Some(compound) => Some(compound),
                None => match modifier(entry)? {
                    (Operation::Override, argument) => {
                        Some(whole(attribute.shape, argument).ok_or(UNTRANSLATABLE)?)
                    }
                    _ => return Err(UNTRANSLATABLE),
                },
            };
        }
        Ok(value)
    }
}

fn modifier(entry: &NbtTag) -> Result<(Operation, &NbtTag), TranslateError> {
    let NbtTag::Compound(compound) = entry else {
        return Err(UNTRANSLATABLE);
    };
    let operation = compound
        .get_string(MODIFIER)
        .and_then(Operation::from_name)
        .ok_or(UNTRANSLATABLE)?;
    let argument = compound.get(ARGUMENT).ok_or(UNTRANSLATABLE)?;
    Ok((operation, argument))
}

fn number(tag: &NbtTag) -> Option<Number> {
    Some(match tag {
        NbtTag::Byte(value) => Number::Integer(i64::from(*value)),
        NbtTag::Short(value) => Number::Integer(i64::from(*value)),
        NbtTag::Int(value) => Number::Integer(i64::from(*value)),
        NbtTag::Long(value) => Number::Integer(*value),
        NbtTag::Float(value) => Number::Float(f64::from(*value)),
        NbtTag::Double(value) => Number::Float(*value),
        _ => return None,
    })
}

fn float(tag: &NbtTag) -> Result<f32, TranslateError> {
    number(tag).map(Number::float).ok_or(UNTRANSLATABLE)
}

fn boolean(tag: &NbtTag) -> Result<bool, TranslateError> {
    number(tag).map(Number::boolean).ok_or(UNTRANSLATABLE)
}

fn unit(tag: Option<&NbtTag>) -> Result<f32, TranslateError> {
    let value = float(tag.ok_or(UNTRANSLATABLE)?)?;
    if Bounds::UNIT.contains(value) {
        Ok(value)
    } else {
        Err(UNTRANSLATABLE)
    }
}

fn float_blend(argument: &NbtTag) -> Result<(f32, f32), TranslateError> {
    let NbtTag::Compound(blend) = argument else {
        return Ok((float(argument)?, 1.0));
    };
    let value = float(blend.get(VALUE).ok_or(UNTRANSLATABLE)?)?;
    let alpha = match blend.get(ALPHA) {
        Some(alpha) => unit(Some(alpha))?,
        None => 1.0,
    };
    Ok((value, alpha))
}

pub(crate) fn rgb_value(tag: &NbtTag) -> Option<[f32; 3]> {
    match tag {
        NbtTag::String(text) => hex_rgb(text),
        other => match number(other) {
            Some(number) => Some(rgb(number.integer() as u32)),
            None => channels(other),
        },
    }
}

fn argb_value(tag: &NbtTag) -> Option<[f32; 4]> {
    match tag {
        NbtTag::String(text) => hex_argb(text),
        other => match number(other) {
            Some(number) => Some(argb(number.integer() as u32)),
            None => channels(other),
        },
    }
}

fn channels<const N: usize>(tag: &NbtTag) -> Option<[f32; N]> {
    let mut out = [0.0; N];
    let filled = match tag {
        NbtTag::List(items) if items.len() == N => out
            .iter_mut()
            .zip(items)
            .all(|(slot, item)| number(item).map(|number| *slot = number.float()).is_some()),
        NbtTag::ByteArray(items) if items.len() == N => {
            for (slot, item) in out.iter_mut().zip(items.iter()) {
                *slot = f32::from(i8::from_ne_bytes([*item]));
            }
            true
        }
        NbtTag::IntArray(items) if items.len() == N => {
            for (slot, item) in out.iter_mut().zip(items) {
                *slot = Number::Integer(i64::from(*item)).float();
            }
            true
        }
        NbtTag::LongArray(items) if items.len() == N => {
            for (slot, item) in out.iter_mut().zip(items) {
                *slot = Number::Integer(*item).float();
            }
            true
        }
        _ => false,
    };
    filled.then_some(out)
}

fn particles(tag: &NbtTag) -> Option<&[NbtTag]> {
    let NbtTag::List(items) = tag else {
        return None;
    };
    items
        .iter()
        .all(|item| {
            item.extract_compound().is_some_and(|entry| {
                entry.get(PARTICLE).is_some() && numbers(entry, &[PROBABILITY])
            })
        })
        .then_some(items.as_slice())
}

fn whole(shape: Shape, tag: &NbtTag) -> Option<&NbtCompound> {
    let compound = tag.extract_compound()?;
    let valid = match shape {
        Shape::BedRule => bed_rule(compound),
        Shape::AmbientSounds => ambient_sounds(compound),
        Shape::BackgroundMusic => background_music(compound),
    };
    valid.then_some(compound)
}

fn numbers(compound: &NbtCompound, names: &[&str]) -> bool {
    names
        .iter()
        .all(|name| compound.get(name).and_then(number).is_some())
}

fn optional_number(compound: &NbtCompound, name: &str) -> bool {
    compound.get(name).is_none_or(|tag| number(tag).is_some())
}

fn sound(tag: Option<&NbtTag>) -> bool {
    match tag {
        Some(NbtTag::String(_)) => true,
        Some(NbtTag::Compound(inline)) => inline.get_string(SOUND_ID).is_some(),
        _ => false,
    }
}

fn bed_rule(rule: &NbtCompound) -> bool {
    BED_CONDITIONS.iter().all(|name| {
        rule.get_string(name)
            .is_some_and(|condition| BED_CONDITION_VALUES.contains(&condition))
    }) && optional_number(rule, EXPLODES)
}

fn background_music(music: &NbtCompound) -> bool {
    MUSIC_SITUATIONS.iter().all(|situation| {
        music.get(situation).is_none_or(|entry| {
            entry.extract_compound().is_some_and(|entry| {
                sound(entry.get(SOUND))
                    && numbers(entry, &MUSIC_DELAYS)
                    && optional_number(entry, REPLACE_CURRENT_MUSIC)
            })
        })
    })
}

fn ambient_sounds(sounds: &NbtCompound) -> bool {
    let addition = |tag: &NbtTag| {
        tag.extract_compound()
            .is_some_and(|addition| sound(addition.get(SOUND)) && numbers(addition, &[TICK_CHANCE]))
    };
    let loop_sound = sounds.get(LOOP).is_none_or(|tag| sound(Some(tag)));
    let mood = sounds.get(MOOD).is_none_or(|mood| {
        mood.extract_compound()
            .is_some_and(|mood| sound(mood.get(SOUND)) && numbers(mood, &MOOD_NUMBERS))
    });
    let additions = sounds
        .get(ADDITIONS)
        .is_none_or(|additions| match additions {
            NbtTag::List(items) => items.iter().all(addition),
            other => addition(other),
        });
    loop_sound && mood && additions
}

pub(crate) fn explodes(rule: &NbtCompound) -> bool {
    rule.get(EXPLODES)
        .and_then(number)
        .is_some_and(Number::boolean)
}
