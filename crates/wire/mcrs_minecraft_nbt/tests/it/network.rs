use mcrs_minecraft_fixtures::unhex;

use std::collections::BTreeMap;

use serde::Deserialize;

use crate::support::{Fault, Tag, fixture, forward, read_network, write_network};

const PENDING: &[&str] = &[
    "string with a four byte sequence",
    "string with a lone high surrogate",
    "string with a lone low surrogate",
    "string with reversed surrogates",
    "string with an overlong two byte form",
    "string with an overlong three byte form",
    "string with an overlong three byte nul",
    "string with an overlong U+0001",
    "float signalling nan",
    "byte array above the quota",
];

#[derive(Deserialize)]
pub(crate) struct Binary {
    pub(crate) network: Vec<Network>,
}

#[derive(Deserialize)]
#[serde(from = "BTreeMap<String, Column>")]
pub(crate) struct Network {
    pub(crate) name: String,
    pub(crate) input: String,
    pub(crate) charge: Option<usize>,
    pub(crate) zeros: Option<usize>,
    pub(crate) suffix: Option<String>,
    pub(crate) result: String,
    pub(crate) rest: usize,
    pub(crate) units: Option<String>,
    pub(crate) written: Option<String>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Column {
    Number(usize),
    Text(String),
}

impl From<BTreeMap<String, Column>> for Network {
    fn from(mut columns: BTreeMap<String, Column>) -> Self {
        let mut text = |key| match columns.remove(key) {
            Some(Column::Text(text)) => Some(text),
            _ => None,
        };
        let (name, input, result) = (text("name"), text("input"), text("result"));
        let (suffix, units, written) = (text("suffix"), text("units"), text("written"));
        let mut number = |key| match columns.remove(key) {
            Some(Column::Number(number)) => Some(number),
            _ => None,
        };
        Network {
            name: name.unwrap_or_default(),
            input: input.unwrap_or_default(),
            charge: number("charge"),
            zeros: number("zeros"),
            suffix,
            result: result.unwrap_or_default(),
            rest: number("rest").unwrap_or_default(),
            units,
            written,
        }
    }
}

impl Network {
    pub(crate) fn bytes(&self) -> Vec<u8> {
        let mut input = unhex(&self.input);
        if let Some(zeros) = self.zeros {
            input.resize(input.len() + zeros, 0);
            input.extend(unhex(self.suffix.as_deref().unwrap_or_default()));
        }
        input
    }
}

#[derive(Deserialize)]
struct Long {
    long_strings: Vec<LongString>,
}

#[derive(Deserialize)]
struct LongString {
    name: String,
    text: String,
    repeat: usize,
    network: Length,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Length {
    Bytes(usize),
    Refused(String),
}

pub(crate) fn units(tag: &Tag) -> String {
    let Tag::String(value) = tag else {
        panic!("not a string: {tag:?}");
    };
    value
        .encode_utf16()
        .map(|unit| format!("{unit:04x}"))
        .collect()
}

#[test]
fn each_network_case_of_the_fixture_reads_and_writes_as_the_game_does() {
    let fixture: Binary = fixture("nbt-binary.json");
    let mut mismatches = Vec::new();
    for case in &fixture.network {
        let name = case.name.as_str();
        if PENDING.contains(&name) {
            continue;
        }
        let input = case.bytes();
        let read = read_network(&input);
        let result = case.result.as_str();
        if result == "refused" {
            if let Ok((tag, rest)) = read {
                mismatches.push(format!("{name}: accepted {tag:?} with {rest} left"));
            }
            continue;
        }
        let (tag, rest) = match read {
            Ok(read) => read,
            Err(fault) => {
                mismatches.push(format!("{name}: refused with {fault:?}"));
                continue;
            }
        };
        if rest != case.rest || tag.is_none() != (result == "absent") {
            mismatches.push(format!("{name}: read {tag:?} with {rest} left"));
            continue;
        }
        let Some(tag) = tag else {
            continue;
        };
        if let Some(expected) = case.units.as_deref()
            && units(&tag) != expected
        {
            mismatches.push(format!("{name}: code units {}", units(&tag)));
        }
        let mut written = match case.written.as_deref() {
            Some(written) => unhex(written),
            None => input[..input.len() - rest].to_vec(),
        };
        if case.zeros.is_some() {
            written = input.clone();
        }
        let ours = write_network(&tag).unwrap();
        if ours != written {
            mismatches.push(format!("{name}: wrote {ours:02x?}"));
        }
        if forward(&input) != Some((&input[..input.len() - rest], rest)) {
            mismatches.push(format!("{name}: the forward changes the bytes"));
        }
    }
    assert!(mismatches.is_empty(), "{mismatches:#?}");
}

#[test]
fn a_refused_input_names_its_fault() {
    let cases = [
        ("0d00", Fault::UnknownKind),
        ("ff00", Fault::UnknownKind),
        ("0a0d00016100", Fault::UnknownKind),
        ("", Fault::Truncated),
        ("030102", Fault::Truncated),
        ("0a", Fault::Truncated),
        ("0a0100016101", Fault::Truncated),
        ("077fffffff00", Fault::Truncated),
        ("0b7fffffff00", Fault::Truncated),
        ("0c7fffffff00", Fault::Truncated),
        ("09047fffffff00", Fault::Truncated),
        ("090a7fffffff", Fault::Truncated),
        ("07ffffffff", Fault::NegativeLength),
        ("0bffffffff", Fault::NegativeLength),
        ("0cffffffff", Fault::NegativeLength),
        ("0903ffffffff", Fault::NegativeLength),
        ("0900ffffffff", Fault::NegativeLength),
        ("090000000001", Fault::EndList),
        ("09007fffffff", Fault::EndList),
        ("08000180", Fault::MalformedString),
        ("080002c341", Fault::MalformedString),
        ("0a0100 01ff0100", Fault::MalformedString),
    ];
    for (input, expected) in cases {
        let bytes = unhex(&input.replace(' ', ""));
        assert_eq!(read_network(&bytes), Err(expected), "{input}");
    }
}

fn entry(key: &str, value: Tag) -> (String, Tag) {
    (key.to_owned(), value)
}

#[test]
fn each_value_has_its_big_endian_bytes() {
    let cases = [
        ("01d6", Tag::Byte(-42)),
        ("021234", Tag::Short(0x1234)),
        ("0380000000", Tag::Int(i32::MIN)),
        ("04fffffffffffffffe", Tag::Long(-2)),
        ("047fffffffffffffff", Tag::Long(i64::MAX)),
        ("05bfc00000", Tag::Float((-1.5f32).to_bits())),
        ("06c002000000000000", Tag::Double((-2.25f64).to_bits())),
        ("0700000000", Tag::ByteArray(Vec::new())),
        (
            "0b00000002ffffffff7fffffff",
            Tag::IntArray(vec![-1, i32::MAX]),
        ),
        ("0c000000018000000000000000", Tag::LongArray(vec![i64::MIN])),
        (
            "080008c3a9eda0bcedbc8d",
            Tag::String("é\u{1F30D}".to_owned()),
        ),
        (
            "09070000000200000002010200000000",
            Tag::List(vec![Tag::ByteArray(vec![1, 2]), Tag::ByteArray(Vec::new())]),
        ),
        (
            "0a0300016200000001010001610200",
            Tag::Compound(vec![entry("b", Tag::Int(1)), entry("a", Tag::Byte(2))]),
        ),
    ];
    for (hex, tag) in cases {
        let bytes = unhex(hex);
        assert_eq!(write_network(&tag), Ok(bytes.clone()), "{tag:?}");
        assert_eq!(read_network(&bytes), Ok((Some(tag), 0)), "{hex}");
    }
}

#[test]
fn a_repeated_key_keeps_its_first_position_and_takes_its_last_value() {
    let bytes = unhex(concat!(
        "0a",
        "0100016201",
        "0100016102",
        "0100016203",
        "0100016304",
        "0800016100017800",
    ));
    let bytes = [&bytes[..bytes.len() - 1], &unhex("010001620500")].concat();
    let expected = Tag::Compound(vec![
        entry("b", Tag::Byte(5)),
        entry("a", Tag::String("x".to_owned())),
        entry("c", Tag::Byte(4)),
    ]);
    assert_eq!(read_network(&bytes), Ok((Some(expected), 0)));
}

#[test]
fn a_string_or_key_over_65535_bytes_is_not_written() {
    let fixture: Long = fixture("nbt-binary.json");
    for case in &fixture.long_strings {
        let name = case.name.as_str();
        let value = case.text.repeat(case.repeat);
        let root = Tag::Compound(vec![entry("a", Tag::String(value.clone()))]);
        let written = write_network(&root).map(|bytes| bytes.len());
        match case.network {
            Length::Bytes(length) => assert_eq!(written, Ok(length), "{name}"),
            Length::Refused(ref result) => {
                assert_eq!(written, Err(Fault::TooLong), "{name}: {result}");
            }
        }
        let key = Tag::Compound(vec![(value, Tag::Byte(0))]);
        assert_eq!(
            write_network(&key).is_ok(),
            matches!(case.network, Length::Bytes(_)),
            "{name} as a key"
        );
    }
}
