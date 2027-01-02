#![cfg(test)]

use core::num::NonZeroI32;
use std::sync::LazyLock;

use mcrs_minecraft_fixtures::fixture;
use mcrs_minecraft_numeric::{self as numeric, Divisor};
use mcrs_minecraft_trig as trig;
use mcrs_minecraft_trig::Sine;
use serde::Deserialize;
use sha2::{Digest, Sha256};

type Rows = Vec<Vec<String>>;

#[derive(Deserialize)]
struct Artefact {
    sine_table: SineTable,
    floor_div_mod: Rows,
    min_max_signum: Rows,
    clamp: Rows,
    log_pow: Rows,
    lerp: Lerp,
    map: Map,
    wrap_degrees: Rows,
    sin_cos: Rows,
    inverse_sqrt_estimate: Rows,
    atan2: Rows,
}

#[derive(Deserialize)]
struct SineTable {
    entries: usize,
    sha256_of_le_bits: String,
    probes: Vec<(usize, String)>,
}

#[derive(Deserialize)]
struct Lerp {
    f32: Rows,
    f64: Rows,
}

#[derive(Deserialize)]
struct Map {
    clamped_f32: Rows,
    clamped_f64: Rows,
    unclamped_f64: Rows,
}

static ARTEFACT: LazyLock<Artefact> =
    LazyLock::new(|| serde_json::from_str(&fixture("numeric").text()).unwrap());

fn f32_of(hex: &str) -> f32 {
    f32::from_bits(u32::from_str_radix(hex, 16).unwrap())
}

fn f64_of(hex: &str) -> f64 {
    f64::from_bits(u64::from_str_radix(hex, 16).unwrap())
}

fn i32_of(text: &str) -> i32 {
    text.parse().unwrap()
}

fn same_f32(actual: f32, expected: &str) -> bool {
    let expected = f32_of(expected);
    actual.to_bits() == expected.to_bits() || (actual.is_nan() && expected.is_nan())
}

fn same_f64(actual: f64, expected: &str) -> bool {
    let expected = f64_of(expected);
    actual.to_bits() == expected.to_bits() || (actual.is_nan() && expected.is_nan())
}

fn check(section: &str, rows: &Rows, agrees: impl Fn(&[String]) -> bool) {
    assert!(!rows.is_empty(), "the section {section} has rows");
    for (index, row) in rows.iter().enumerate() {
        assert!(agrees(row), "{section} row {index} disagrees: {row:?}");
    }
}

fn sha256_hex(table: &[f32]) -> String {
    let bytes: Vec<u8> = table.iter().flat_map(|entry| entry.to_le_bytes()).collect();
    Sha256::digest(&bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

#[test]
fn sine_tables_match_the_artefact() {
    let artefact = &ARTEFACT.sine_table;
    let step = std::f64::consts::TAU / artefact.entries as f64;
    let current: Vec<f32> = (0..artefact.entries)
        .map(|index| Sine::Nearest.sin(index as f64 * step))
        .collect();
    assert_eq!(sha256_hex(&current), artefact.sha256_of_le_bits);
    for (index, bits) in &artefact.probes {
        assert!(same_f32(current[*index], bits), "sine_table probe {index}");
    }
}

#[test]
fn conversions_match_the_artefact() {
    check("floor_div_mod", &ARTEFACT.floor_div_mod, |row| {
        let (a, b) = (i32_of(&row[0]), i32_of(&row[1]));
        let Some(divisor) = NonZeroI32::new(b).map(Divisor::<NonZeroI32>::new) else {
            return false;
        };
        let quotient = match (a, b) {
            (i32::MIN, -1) => None,
            _ => Some(i32_of(&row[2])),
        };
        divisor.checked_floor_div(a) == quotient && divisor.floor_mod(a) == i32_of(&row[3])
    });
}

#[test]
fn comparisons_match_the_artefact() {
    check("min_max_signum", &ARTEFACT.min_max_signum, |row| {
        let (a, b) = (f32_of(&row[0]), f32_of(&row[1]));
        same_f32(numeric::min_f32(a, b), &row[2]) && same_f32(numeric::max_f32(a, b), &row[3])
    });
    check("clamp", &ARTEFACT.clamp, |row| {
        let [value, low, high] = [&row[0], &row[1], &row[2]].map(|hex| f32_of(hex));
        same_f32(numeric::clamp_f32(value, low, high), &row[3])
    });
}

#[test]
fn power_matches_the_artefact() {
    check("log_pow", &ARTEFACT.log_pow, |row| {
        let (a, b) = (f32_of(&row[0]), f32_of(&row[1]));
        same_f32(numeric::pow_f32(a, b), &row[3])
    });
}

#[test]
fn interpolations_match_the_artefact() {
    check("lerp.f32", &ARTEFACT.lerp.f32, |row| {
        let [t, start, end] = [&row[0], &row[1], &row[2]].map(|hex| f32_of(hex));
        same_f32(numeric::lerp(t, start, end), &row[3])
    });
    check("lerp.f64", &ARTEFACT.lerp.f64, |row| {
        let [t, start, end] = [&row[0], &row[1], &row[2]].map(|hex| f64_of(hex));
        same_f64(numeric::lerp(t, start, end), &row[3])
    });
    let map = &ARTEFACT.map;
    check("map.clamped_f32", &map.clamped_f32, |row| {
        let [v, a, b, c, e] = [&row[0], &row[1], &row[2], &row[3], &row[4]].map(|hex| f32_of(hex));
        same_f32(numeric::remap_clamped(v, a, b, c, e), &row[5])
    });
    check("map.clamped_f64", &map.clamped_f64, |row| {
        let [v, a, b, c, e] = [&row[0], &row[1], &row[2], &row[3], &row[4]].map(|hex| f64_of(hex));
        same_f64(numeric::remap_clamped(v, a, b, c, e), &row[5])
    });
    check("map.unclamped_f64", &map.unclamped_f64, |row| {
        let [v, a, b, c, e] = [&row[0], &row[1], &row[2], &row[3], &row[4]].map(|hex| f64_of(hex));
        same_f64(numeric::remap(v, a, b, c, e), &row[5])
    });
}

#[test]
fn angles_match_the_artefact() {
    check("wrap_degrees", &ARTEFACT.wrap_degrees, |row| {
        same_f32(trig::wrap_degrees(f32_of(&row[0])), &row[1])
    });
    check("sin_cos", &ARTEFACT.sin_cos, |row| {
        let x = f64_of(&row[0]);
        same_f32(Sine::Nearest.sin(x), &row[1]) && same_f32(Sine::Nearest.cos(x), &row[2])
    });
}

#[test]
fn arctangent_matches_the_artefact() {
    check(
        "inverse_sqrt_estimate",
        &ARTEFACT.inverse_sqrt_estimate,
        |row| same_f64(trig::inverse_sqrt_estimate(f64_of(&row[0])), &row[1]),
    );
    check("atan2", &ARTEFACT.atan2, |row| {
        same_f64(trig::atan2(f64_of(&row[0]), f64_of(&row[1])), &row[2])
    });
}
