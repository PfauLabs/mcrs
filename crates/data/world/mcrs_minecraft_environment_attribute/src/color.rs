use std::fmt::Write as _;

use mcrs_minecraft_environment_modifier::{Number, argb, byte, hex_argb, hex_rgb, rgb};
use mcrs_minecraft_nbt::nbt_tag::NbtTag;

use crate::read_error::AttributeReadError;

#[must_use]
pub fn rgb_hex([red, green, blue]: [f32; 3]) -> String {
    hex(&[red, green, blue])
}

#[must_use]
pub fn argb_hex([red, green, blue, alpha]: [f32; 4]) -> String {
    hex(&[alpha, red, green, blue])
}

fn hex(channels: &[f32]) -> String {
    let mut text = String::with_capacity(1 + 2 * channels.len());
    text.push('#');
    for channel in channels {
        let _ = write!(text, "{:02x}", byte(*channel));
    }
    text
}

fn integer(tag: &NbtTag) -> Option<i64> {
    match tag {
        NbtTag::Byte(value) => Some(i64::from(*value)),
        NbtTag::Short(value) => Some(i64::from(*value)),
        NbtTag::Int(value) => Some(i64::from(*value)),
        NbtTag::Long(value) => Some(*value),
        _ => None,
    }
}

pub(crate) fn number(tag: &NbtTag) -> Option<Number> {
    match tag {
        NbtTag::Float(value) => Some(Number::Float(f64::from(*value))),
        NbtTag::Double(value) => Some(Number::Float(*value)),
        other => integer(other).map(Number::Integer),
    }
}

fn channels<const N: usize>(tag: &NbtTag) -> Option<[f32; N]> {
    let NbtTag::List(items) = tag else {
        return None;
    };
    let mut out = [0.0; N];
    if items.len() != N {
        return None;
    }
    for (slot, item) in out.iter_mut().zip(items) {
        *slot = number(item)?.float();
    }
    Some(out)
}

pub(crate) fn read_rgb(tag: &NbtTag) -> Result<[f32; 3], AttributeReadError> {
    let read = match tag {
        NbtTag::String(text) => hex_rgb(text),
        NbtTag::List(_) => channels::<3>(tag),
        other => integer(other).map(|value| rgb(value as u32)),
    };
    read.ok_or(AttributeReadError::Expected(
        "`#rrggbb`, an int or three floats",
    ))
}

pub(crate) fn read_argb(tag: &NbtTag) -> Result<[f32; 4], AttributeReadError> {
    let read = match tag {
        NbtTag::String(text) => hex_argb(text),
        NbtTag::List(_) => channels::<4>(tag),
        other => integer(other).map(|value| argb(value as u32)),
    };
    read.ok_or(AttributeReadError::Expected(
        "`#aarrggbb`, an int or four floats",
    ))
}
