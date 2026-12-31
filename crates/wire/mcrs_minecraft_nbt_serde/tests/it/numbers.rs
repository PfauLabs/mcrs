use std::fmt;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::support::{ByteArray, IntArray, LongArray, each_source, fixture, hex, written};

const PENDING_NUMBERS: &[(&str, &str)] = &[
    ("short 200", "byte"),
    ("short -32768", "byte"),
    ("int 255", "byte"),
    ("int 256", "byte"),
    ("int 40000", "byte"),
    ("int 40000", "short"),
    ("int 16777217", "byte"),
    ("int 16777217", "short"),
    ("long 4294967297", "byte"),
    ("long 4294967297", "short"),
    ("long 4294967297", "int"),
    ("long 9007199254740993", "byte"),
    ("long 9007199254740993", "short"),
    ("long 9007199254740993", "int"),
    ("long 9223372036854775807", "byte"),
    ("long 9223372036854775807", "short"),
    ("long 9223372036854775807", "int"),
    ("float 300", "byte"),
    ("float NaN", "byte"),
    ("float NaN", "short"),
    ("float NaN", "int"),
    ("float NaN", "long"),
    ("float infinity", "byte"),
    ("float infinity", "short"),
    ("float infinity", "int"),
    ("float infinity", "long"),
    ("double 200", "byte"),
    ("double 1e30", "byte"),
    ("double 1e30", "short"),
    ("double 1e30", "int"),
    ("double 1e30", "long"),
    ("double -1e30", "byte"),
    ("double -1e30", "short"),
    ("double -1e30", "int"),
    ("double -1e30", "long"),
    ("double NaN", "byte"),
    ("double NaN", "short"),
    ("double NaN", "int"),
    ("double NaN", "long"),
];

const PENDING_SEQUENCES: &[(&str, &str)] = &[
    ("int list", "byte_list"),
    ("int list", "byte_array"),
    ("int array", "byte_list"),
    ("int array", "byte_array"),
    ("long array", "byte_list"),
    ("long array", "int_list"),
    ("long array", "byte_array"),
    ("long array", "int_array"),
];

#[derive(Deserialize)]
struct Binary {
    numbers: Vec<Number>,
    sequences: Vec<Sequence>,
}

#[derive(Deserialize)]
struct Number {
    name: String,
    input: String,
    codec_byte: i8,
    codec_short: i16,
    codec_int: i32,
    codec_long: i64,
    codec_float_bits: String,
    codec_double_bits: String,
    codec_flag: bool,
}

#[derive(Deserialize)]
struct Sequence {
    name: String,
    input: String,
    byte_list: String,
    int_list: String,
    long_list: String,
    byte_array: String,
    int_array: String,
    long_array: String,
}

fn check<T: DeserializeOwned + PartialEq + fmt::Debug>(
    mismatches: &mut Vec<String>,
    name: &str,
    field: &str,
    input: &[u8],
    expected: T,
) {
    let pending = PENDING_NUMBERS.contains(&(name, field));
    for (source, read) in each_source::<T>(input) {
        if pending && source != "walk" {
            continue;
        }
        match read {
            Ok(read) if read == expected => {}
            read => mismatches.push(format!("{name} {field} {source}: {read:?}")),
        }
    }
}

#[test]
fn a_typed_read_converts_each_numeric_tag_as_the_game_does() {
    let fixture: Binary = fixture("nbt-binary.json");
    let mut mismatches = Vec::new();
    for case in &fixture.numbers {
        let name = case.name.as_str();
        let input = hex(&case.input);
        let bits = |value: &str| u64::from_str_radix(value, 16).unwrap();
        let all = &mut mismatches;
        check(all, name, "byte", &input, case.codec_byte);
        check(all, name, "short", &input, case.codec_short);
        check(all, name, "int", &input, case.codec_int);
        check(all, name, "long", &input, case.codec_long);
        check(all, name, "flag", &input, case.codec_flag);
        let float = f32::from_bits(bits(&case.codec_float_bits) as u32);
        let double = f64::from_bits(bits(&case.codec_double_bits));
        if float.is_nan() {
            for (source, read) in each_source::<f32>(&input) {
                if !read.as_ref().is_ok_and(|read| read.is_nan()) {
                    all.push(format!("{name} float {source}: {read:?}"));
                }
            }
            for (source, read) in each_source::<f64>(&input) {
                if !read.as_ref().is_ok_and(|read| read.is_nan()) {
                    all.push(format!("{name} double {source}: {read:?}"));
                }
            }
        } else {
            check(all, name, "float", &input, float);
            check(all, name, "double", &input, double);
        }
    }
    assert!(mismatches.is_empty(), "{mismatches:#?}");
}

fn sequence<T: DeserializeOwned + Serialize + fmt::Debug>(
    mismatches: &mut Vec<String>,
    case: &Sequence,
    target: &str,
    expected: &str,
) {
    let name = case.name.as_str();
    let pending = PENDING_SEQUENCES.contains(&(name, target));
    for (source, read) in each_source::<T>(&hex(&case.input)) {
        if pending && source != "walk" {
            continue;
        }
        let ours = read.as_ref().ok().and_then(|value| written(value));
        let wanted = (expected != "refused").then(|| hex(expected));
        if ours != wanted {
            mismatches.push(format!("{name} as {target}, {source}: {read:?}"));
        }
    }
}

#[test]
fn a_typed_read_takes_each_sequence_tag_as_the_game_does() {
    let fixture: Binary = fixture("nbt-binary.json");
    let mut mismatches = Vec::new();
    for case in &fixture.sequences {
        let all = &mut mismatches;
        sequence::<Vec<i8>>(all, case, "byte_list", &case.byte_list);
        sequence::<Vec<i32>>(all, case, "int_list", &case.int_list);
        sequence::<Vec<i64>>(all, case, "long_list", &case.long_list);
        sequence::<ByteArray>(all, case, "byte_array", &case.byte_array);
        sequence::<IntArray>(all, case, "int_array", &case.int_array);
        sequence::<LongArray>(all, case, "long_array", &case.long_array);
    }
    assert!(mismatches.is_empty(), "{mismatches:#?}");
}
