use std::fmt::Write as _;

use mcrs_minecraft_dispatch::{Buffered, BufferedView};
use mcrs_minecraft_environment_modifier::{Number, argb, byte, hex_argb, hex_rgb, rgb};
use mcrs_minecraft_nbt_serde::ArrayKind;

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

pub(crate) fn number(value: BufferedView<'_>) -> Option<Number> {
    match *value.value() {
        Buffered::F32(number) => Some(Number::Float(f64::from(number))),
        Buffered::F64(number) => Some(Number::Float(number)),
        Buffered::U64(number) if i64::try_from(number).is_err() => {
            Some(Number::Float(number as f64))
        }
        _ => value.integer().map(Number::Integer),
    }
}

pub(crate) fn byte_flag(value: BufferedView<'_>) -> Option<bool> {
    let byte = match *value.value() {
        Buffered::I8(byte) => Some(i64::from(byte)),
        Buffered::Bool(flag) if value.is_human_readable() => Some(i64::from(flag)),
        _ if value.is_human_readable() => value.integer(),
        _ => None,
    };
    match byte {
        Some(0) => Some(false),
        Some(1) => Some(true),
        _ => None,
    }
}

fn list_channels<const N: usize>(value: BufferedView<'_>) -> Option<[f32; N]> {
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

fn array_channels<const N: usize>(value: BufferedView<'_>) -> Option<[f32; N]> {
    let Buffered::Array(kind, payload) = value.value() else {
        return None;
    };
    let items: Vec<f32> = match kind {
        ArrayKind::Byte => payload
            .iter()
            .map(|item| f32::from(i8::from_ne_bytes([*item])))
            .collect(),
        ArrayKind::Int => (payload.as_chunks().0.iter())
            .map(|&chunk| Number::Integer(i64::from(i32::from_be_bytes(chunk))).float())
            .collect(),
        ArrayKind::Long => (payload.as_chunks().0.iter())
            .map(|&chunk| Number::Integer(i64::from_be_bytes(chunk)).float())
            .collect(),
    };
    items.try_into().ok()
}

fn channels<const N: usize>(value: BufferedView<'_>, form: Form) -> Option<[f32; N]> {
    match form {
        Form::File => list_channels(value),
        Form::Network => list_channels(value).or_else(|| array_channels(value)),
    }
}

fn packed(value: BufferedView<'_>, form: Form) -> Option<u32> {
    let number = match form {
        Form::File => value.integer().map(Number::Integer),
        Form::Network => number(value),
    };
    number.map(|number| number.integer() as u32)
}

pub(crate) fn read_rgb(
    value: BufferedView<'_>,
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
    value: BufferedView<'_>,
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
