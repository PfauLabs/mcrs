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

#[derive(Clone, Copy)]
pub(crate) enum Form {
    File,
    Network,
}

pub(crate) fn number(tag: &NbtTag) -> Option<Number> {
    match tag {
        NbtTag::Float(value) => Some(Number::Float(f64::from(*value))),
        NbtTag::Double(value) => Some(Number::Float(*value)),
        NbtTag::Byte(value) => Some(Number::Integer(i64::from(*value))),
        NbtTag::Short(value) => Some(Number::Integer(i64::from(*value))),
        NbtTag::Int(value) => Some(Number::Integer(i64::from(*value))),
        NbtTag::Long(value) => Some(Number::Integer(*value)),
        _ => None,
    }
}

pub(crate) fn integer(tag: &NbtTag) -> Option<i64> {
    match tag {
        NbtTag::Byte(value) => Some(i64::from(*value)),
        NbtTag::Short(value) => Some(i64::from(*value)),
        NbtTag::Int(value) => Some(i64::from(*value)),
        NbtTag::Long(value) => Some(*value),
        _ => None,
    }
}

fn list_channels<const N: usize>(tag: &NbtTag) -> Option<[f32; N]> {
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

fn array_channels<const N: usize>(tag: &NbtTag) -> Option<[f32; N]> {
    let mut out = [0.0; N];
    match tag {
        NbtTag::ByteArray(items) if items.len() == N => {
            for (slot, item) in out.iter_mut().zip(items.iter()) {
                *slot = f32::from(i8::from_ne_bytes([*item]));
            }
        }
        NbtTag::IntArray(items) if items.len() == N => {
            for (slot, item) in out.iter_mut().zip(items) {
                *slot = Number::Integer(i64::from(*item)).float();
            }
        }
        NbtTag::LongArray(items) if items.len() == N => {
            for (slot, item) in out.iter_mut().zip(items) {
                *slot = Number::Integer(*item).float();
            }
        }
        _ => return None,
    }
    Some(out)
}

fn channels<const N: usize>(tag: &NbtTag, form: Form) -> Option<[f32; N]> {
    match form {
        Form::File => list_channels(tag),
        Form::Network => list_channels(tag).or_else(|| array_channels(tag)),
    }
}

fn packed(tag: &NbtTag, form: Form) -> Option<u32> {
    let number = match form {
        Form::File => integer(tag).map(Number::Integer),
        Form::Network => number(tag),
    };
    number.map(|number| number.integer() as u32)
}

pub(crate) fn read_rgb(tag: &NbtTag, form: Form) -> Result<[f32; 3], AttributeReadError> {
    let read = match tag {
        NbtTag::String(text) => hex_rgb(text),
        other => packed(other, form)
            .map(rgb)
            .or_else(|| channels::<3>(other, form)),
    };
    read.ok_or(AttributeReadError::Expected(
        "`#rrggbb`, an int or three floats",
    ))
}

pub(crate) fn read_argb(tag: &NbtTag, form: Form) -> Result<[f32; 4], AttributeReadError> {
    let read = match tag {
        NbtTag::String(text) => hex_argb(text),
        other => packed(other, form)
            .map(argb)
            .or_else(|| channels::<4>(other, form)),
    };
    read.ok_or(AttributeReadError::Expected(
        "`#aarrggbb`, an int or four floats",
    ))
}
