use alloc::string::{String, ToString};
use alloc::vec::Vec;

use mcrs_minecraft_numeric::lerp;
use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_wire::Hex;

pub(crate) const ATTRIBUTES: &str = "attributes";
pub(crate) const SKYBOX: &str = "skybox";
pub(crate) const SKYBOX_END: &str = "end";
const MODIFIER: &str = "modifier";
const ARGUMENT: &str = "argument";
const VALUE: &str = "value";
const ALPHA: &str = "alpha";
const BRIGHTNESS: &str = "brightness";
const FACTOR: &str = "factor";
const OVERRIDE: &str = "override";
const CHANNEL: f32 = 255.0;
const GRAY: [f32; 3] = [0.3, 0.59, 0.11];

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
pub(crate) struct Layers<'a> {
    pub(crate) dimension: Option<&'a NbtCompound>,
    pub(crate) biome: Option<&'a NbtCompound>,
}

impl<'a> Layers<'a> {
    fn entries(self, attribute: &str) -> impl Iterator<Item = (&'a str, &'a NbtTag)> {
        [self.dimension, self.biome]
            .into_iter()
            .flatten()
            .filter_map(move |map| map.get(attribute))
            .map(modifier)
    }

    pub(crate) fn float(self, attribute: &str, default: f32) -> f32 {
        self.entries(attribute)
            .fold(default, |subject, (modifier, argument)| {
                float_modifier(subject, modifier, argument).unwrap_or(subject)
            })
    }

    pub(crate) fn boolean(self, attribute: BooleanAttribute) -> bool {
        self.entries(attribute.key)
            .fold(attribute.default, |subject, (modifier, argument)| {
                let Some(argument) = boolean(argument) else {
                    return subject;
                };
                match modifier {
                    OVERRIDE => argument,
                    "and" => subject && argument,
                    "nand" => !(subject && argument),
                    "or" => subject || argument,
                    "nor" => !(subject || argument),
                    "xor" => subject != argument,
                    "xnor" => subject == argument,
                    _ => subject,
                }
            })
    }

    pub(crate) fn rgb(self, attribute: &str, default: u32) -> u32 {
        let start = channels(default);
        let [red, green, blue] =
            self.entries(attribute)
                .fold(start, |subject, (modifier, argument)| {
                    rgb_modifier(subject, modifier, argument).unwrap_or(subject)
                });
        (packed(red) << 16) | (packed(green) << 8) | packed(blue)
    }

    pub(crate) fn list(self, attribute: &str) -> Vec<NbtTag> {
        self.entries(attribute)
            .fold(Vec::new(), |mut subject, (modifier, argument)| {
                let NbtTag::List(argument) = argument else {
                    return subject;
                };
                match modifier {
                    OVERRIDE => argument.clone(),
                    "append" => {
                        subject.extend(argument.iter().cloned());
                        subject
                    }
                    _ => subject,
                }
            })
    }

    pub(crate) fn whole(self, attribute: &str) -> Option<&'a NbtCompound> {
        self.entries(attribute)
            .filter(|(modifier, _)| *modifier == OVERRIDE)
            .filter_map(|(_, argument)| argument.extract_compound())
            .last()
    }
}

fn modifier(entry: &NbtTag) -> (&str, &NbtTag) {
    if let NbtTag::Compound(compound) = entry
        && let (Some(modifier), Some(argument)) =
            (compound.get_string(MODIFIER), compound.get(ARGUMENT))
    {
        return (modifier, argument);
    }
    (OVERRIDE, entry)
}

fn float_modifier(subject: f32, modifier: &str, argument: &NbtTag) -> Option<f32> {
    if modifier == "alpha_blend" {
        let (value, alpha) = match argument {
            NbtTag::Compound(blend) => (
                number(blend.get(VALUE)?)?,
                blend.get(ALPHA).and_then(number).unwrap_or(1.0),
            ),
            other => (number(other)?, 1.0),
        };
        return Some(lerp(alpha, subject, value));
    }
    let argument = number(argument)?;
    let result = match modifier {
        OVERRIDE => argument,
        "add" => subject + argument,
        "subtract" => subject - argument,
        "multiply" => subject * argument,
        "minimum" if subject.is_nan() || argument.is_nan() => f32::NAN,
        "minimum" => subject.min(argument),
        "maximum" if subject.is_nan() || argument.is_nan() => f32::NAN,
        "maximum" => subject.max(argument),
        _ => return None,
    };
    Some(result)
}

fn rgb_modifier(subject: [f32; 3], modifier: &str, argument: &NbtTag) -> Option<[f32; 3]> {
    if modifier == "blend_to_gray" {
        let NbtTag::Compound(blend) = argument else {
            return None;
        };
        let brightness = number(blend.get(BRIGHTNESS)?)?;
        let factor = number(blend.get(FACTOR)?)?;
        let [red, green, blue] = subject;
        let gray = GRAY[0] * red + GRAY[1] * green + GRAY[2] * blue;
        let target = (gray * brightness).clamp(0.0, 1.0);
        return Some(subject.map(|channel| lerp(factor, channel, target)));
    }
    let (alpha, colour) = color(argument)?;
    let pairs = |f: fn(f32, f32) -> f32| {
        let mut result = subject;
        for (channel, value) in result.iter_mut().zip(colour) {
            *channel = f(*channel, value);
        }
        result
    };
    let result = match modifier {
        OVERRIDE => colour,
        "add" => pairs(|s, a| (s + a).min(1.0)),
        "subtract" => pairs(|s, a| (s - a).max(0.0)),
        "multiply" => pairs(|s, a| s * a),
        "alpha_blend" if alpha == 0.0 => subject,
        "alpha_blend" => {
            let mut result = subject;
            for (channel, value) in result.iter_mut().zip(colour) {
                *channel = lerp(alpha, *channel, value);
            }
            result
        }
        _ => return None,
    };
    Some(result)
}

pub(crate) fn rgb_value(tag: &NbtTag) -> Option<u32> {
    let (_, [red, green, blue]) = color(tag)?;
    Some((packed(red) << 16) | (packed(green) << 8) | packed(blue))
}

fn color(tag: &NbtTag) -> Option<(f32, [f32; 3])> {
    if let NbtTag::List(parts) = tag {
        let [red, green, blue] = parts.as_slice() else {
            return None;
        };
        return Some((1.0, [number(red)?, number(green)?, number(blue)?]));
    }
    let argb = match tag {
        NbtTag::Int(value) => u32::from_ne_bytes(value.to_ne_bytes()),
        NbtTag::String(text) => {
            let digits = text.strip_prefix('#')?;
            let value = Hex::parse_u32(digits)?;
            match digits.len() {
                6 => value | 0xFF00_0000,
                8 => value,
                _ => return None,
            }
        }
        _ => return None,
    };
    let alpha = channel(argb >> 24);
    Some((
        alpha,
        [channel(argb >> 16), channel(argb >> 8), channel(argb)],
    ))
}

fn channels(rgb: u32) -> [f32; 3] {
    [channel(rgb >> 16), channel(rgb >> 8), channel(rgb)]
}

fn channel(bits: u32) -> f32 {
    f32::from(u8::try_from(bits & 0xFF).unwrap_or(u8::MAX)) / CHANNEL
}

pub(crate) fn packed(channel: f32) -> u32 {
    (channel.clamp(0.0, 1.0) * CHANNEL) as u32
}

pub(crate) fn number(tag: &NbtTag) -> Option<f32> {
    match tag {
        NbtTag::Byte(value) => Some(f32::from(*value)),
        NbtTag::Short(value) => Some(f32::from(*value)),
        NbtTag::Int(value) => Some(*value as f32),
        NbtTag::Long(value) => Some(*value as f32),
        NbtTag::Float(value) => Some(*value),
        NbtTag::Double(value) => Some(*value as f32),
        _ => None,
    }
}

fn boolean(tag: &NbtTag) -> Option<bool> {
    match tag {
        NbtTag::Byte(value) => Some(*value != 0),
        _ => None,
    }
}
