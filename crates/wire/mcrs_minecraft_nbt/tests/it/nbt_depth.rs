use mcrs_minecraft_fixtures::workspace_root;
use std::fs;
use std::io::Cursor;

use mcrs_minecraft_nbt::nbt_read_helper::{NbtReadHelper, get_nbt_string};
use mcrs_minecraft_nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_nbt::{
    BYTE_ARRAY_ID, BYTE_ID, COMPOUND_ID, DOUBLE_ID, END_ID, FLOAT_ID, INT_ID, LIST_ID, LONG_ID,
    Nbt, SHORT_ID, split_wire,
};
use mcrs_minecraft_wire::Decode;
use serde::Deserialize;

#[derive(Deserialize)]
struct Fixture {
    cases: Vec<Case>,
}

#[derive(Deserialize)]
struct Case {
    compounds: usize,
    inner: Inner,
    network: Outcome,
    saved: Outcome,
    saved_skipped: Outcome,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Inner {
    None,
    ByteList,
    ShortList,
    IntList,
    LongList,
    FloatList,
    DoubleList,
    EmptyList,
    EmptyCompoundList,
    CompoundList,
    ByteArray,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Outcome {
    Accepted,
    Refused,
}

impl Outcome {
    fn of(accepted: bool) -> Self {
        if accepted {
            Outcome::Accepted
        } else {
            Outcome::Refused
        }
    }
}

fn list(element: u8, len: i32, payload: &[u8]) -> Vec<u8> {
    [&[LIST_ID, element][..], &len.to_be_bytes(), payload].concat()
}

fn inner_entry(inner: Inner) -> Vec<u8> {
    let value = match inner {
        Inner::None => return Vec::new(),
        Inner::ByteList => list(BYTE_ID, 1, &[0; 1]),
        Inner::ShortList => list(SHORT_ID, 1, &[0; 2]),
        Inner::IntList => list(INT_ID, 1, &[0; 4]),
        Inner::LongList => list(LONG_ID, 1, &[0; 8]),
        Inner::FloatList => list(FLOAT_ID, 1, &[0; 4]),
        Inner::DoubleList => list(DOUBLE_ID, 1, &[0; 8]),
        Inner::EmptyList => list(END_ID, 0, &[]),
        Inner::EmptyCompoundList => list(COMPOUND_ID, 0, &[]),
        Inner::CompoundList => list(COMPOUND_ID, 1, &[END_ID]),
        Inner::ByteArray => [&[BYTE_ARRAY_ID][..], &i32::to_be_bytes(1), &[0]].concat(),
    };
    let (kind, payload) = value.split_at(1);
    [kind, &[0, 1, b'a'], payload].concat()
}

pub(crate) fn chain_body(compounds: usize, inner: Inner) -> Vec<u8> {
    let mut bytes = Vec::new();
    for _ in 1..compounds {
        bytes.extend_from_slice(&[COMPOUND_ID, 0, 1, b'a']);
    }
    bytes.extend(inner_entry(inner));
    bytes.resize(bytes.len() + compounds, END_ID);
    bytes
}

fn network_reads(network: &[u8]) -> [bool; 3] {
    let mut kept = network;
    let mut kept_compound = network;
    let mut skipped = network;
    [
        NbtTag::decode(&mut kept).is_ok_and(|_| kept.is_empty()),
        NbtCompound::decode(&mut kept_compound).is_ok_and(|_| kept_compound.is_empty()),
        split_wire(&mut skipped).is_ok_and(|_| skipped.is_empty()),
    ]
}

fn saved_skip(saved: &[u8]) -> bool {
    let mut cursor = Cursor::new(saved);
    let mut reader = NbtReadHelper::new(&mut cursor);
    let skipped = reader
        .read_root_kind()
        .and_then(|_| get_nbt_string(&mut reader))
        .and_then(|_| NbtTag::skip_data(&mut reader, COMPOUND_ID));
    skipped.is_ok() && cursor.position() == saved.len() as u64
}

#[test]
fn each_reader_refuses_a_level_above_512_as_the_fixture_does() {
    let path = workspace_root().join("docs/spec/fixtures/nbt-depth.json");
    let fixture: Fixture = serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap();
    let mut mismatches = Vec::new();
    for case in fixture.cases {
        let body = chain_body(case.compounds, case.inner);
        let network = [&[COMPOUND_ID][..], &body].concat();
        let saved = [&[COMPOUND_ID, 0, 0][..], &body].concat();
        let row = format!("{} compounds, {:?}", case.compounds, case.inner);
        let [network_keep, network_compound, network_skip] = network_reads(&network);
        let saved_keep = Nbt::read(&mut NbtReadHelper::new(Cursor::new(&saved))).is_ok();
        let reads = [
            ("network keep", network_keep, case.network),
            ("network compound keep", network_compound, case.network),
            ("network skip", network_skip, case.network),
            ("saved keep", saved_keep, case.saved),
            ("saved skip", saved_skip(&saved), case.saved_skipped),
        ];
        for (reader, accepted, expected) in reads {
            if Outcome::of(accepted) != expected {
                mismatches.push(format!("{reader}, {row}: expected {expected:?}"));
            }
        }
    }
    assert!(mismatches.is_empty(), "{mismatches:#?}");
}
