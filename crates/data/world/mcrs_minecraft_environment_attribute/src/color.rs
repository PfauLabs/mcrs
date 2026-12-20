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

pub(crate) fn read_rgb(tag: &NbtTag) -> Result<[f32; 3], AttributeReadError> {
    let read = match tag {
        NbtTag::String(text) => hex_rgb(text),
        other => number(other)
            .map(|number| rgb(number.integer() as u32))
            .or_else(|| channels::<3>(other)),
    };
    read.ok_or(AttributeReadError::Expected(
        "`#rrggbb`, an int or three floats",
    ))
}

pub(crate) fn read_argb(tag: &NbtTag) -> Result<[f32; 4], AttributeReadError> {
    let read = match tag {
        NbtTag::String(text) => hex_argb(text),
        other => number(other)
            .map(|number| argb(number.integer() as u32))
            .or_else(|| channels::<4>(other)),
    };
    read.ok_or(AttributeReadError::Expected(
        "`#aarrggbb`, an int or four floats",
    ))
}
