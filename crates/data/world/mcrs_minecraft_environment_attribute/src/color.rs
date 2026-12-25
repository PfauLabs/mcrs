use std::fmt::Write as _;

use mcrs_minecraft_data_value::{DataKind, DataValueRef};
use mcrs_minecraft_environment_modifier::{Number, argb, byte, hex_argb, hex_rgb, rgb};
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use serde::de::value;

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

pub(crate) fn number(value: DataValueRef<'_>) -> Option<Number> {
    match value.integer() {
        Some(number) if number != 0 => Some(Number::Integer(number)),
        _ => value.float().map(Number::Float),
    }
}

pub(crate) fn byte_flag(value: DataValueRef<'_>) -> Option<bool> {
    match value.as_nbt() {
        Some(NbtTag::Byte(0)) => Some(false),
        Some(NbtTag::Byte(1)) => Some(true),
        Some(_) => None,
        None if value.kind() == DataKind::Bool => value.read::<bool, value::Error>().ok(),
        None => None,
    }
}

fn list_channels<const N: usize>(value: DataValueRef<'_>) -> Option<[f32; N]> {
    let items = value.items()?;
    let mut out = [0.0; N];
    if items.len() != N {
        return None;
    }
    for (slot, item) in out.iter_mut().zip(items) {
        *slot = number(item)?.float();
    }
    Some(out)
}

fn channels<const N: usize>(value: DataValueRef<'_>, form: Form) -> Option<[f32; N]> {
    let array = matches!(
        value.as_nbt(),
        Some(NbtTag::ByteArray(_) | NbtTag::IntArray(_) | NbtTag::LongArray(_))
    );
    match form {
        Form::File if array => None,
        Form::File | Form::Network => list_channels(value),
    }
}

fn packed(value: DataValueRef<'_>, form: Form) -> Option<u32> {
    let number = match form {
        Form::File => value.integer().map(Number::Integer),
        Form::Network => number(value),
    };
    number.map(|number| number.integer() as u32)
}

pub(crate) fn read_rgb(
    value: DataValueRef<'_>,
    form: Form,
) -> Result<[f32; 3], AttributeReadError> {
    let read = match value.as_str() {
        Some(text) => hex_rgb(text),
        None => packed(value, form)
            .map(rgb)
            .or_else(|| channels::<3>(value, form)),
    };
    read.ok_or(AttributeReadError::Expected(
        "`#rrggbb`, an int or three floats",
    ))
}

pub(crate) fn read_argb(
    value: DataValueRef<'_>,
    form: Form,
) -> Result<[f32; 4], AttributeReadError> {
    let read = match value.as_str() {
        Some(text) => hex_argb(text),
        None => packed(value, form)
            .map(argb)
            .or_else(|| channels::<4>(value, form)),
    };
    read.ok_or(AttributeReadError::Expected(
        "`#aarrggbb`, an int or four floats",
    ))
}
