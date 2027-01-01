use mcrs_minecraft_fixtures::unhex;
use mcrs_minecraft_nbt::{Budget, Compare, NetworkTag, same_value};
use mcrs_test_alloc::allocations;

use serde::Deserialize;

use crate::support::{Tag, equal, fixture, matches, read_network, same_hash};

const PENDING: &[&str] = &[];

#[derive(Deserialize)]
struct Binary {
    comparisons: Vec<Comparison>,
}

#[derive(Deserialize)]
struct Comparison {
    name: String,
    left: String,
    right: String,
    equal: bool,
    left_matches_right: bool,
}

fn read(bytes: &str) -> Tag {
    let (tag, _) = read_network(&unhex(bytes)).unwrap();
    tag.expect("a present root")
}

#[test]
fn each_comparison_of_the_fixture_gives_the_result_of_the_game() {
    let fixture: Binary = fixture("nbt-binary.json");
    let mut mismatches = Vec::new();
    for case in fixture.comparisons {
        let name = case.name.as_str();
        if PENDING.contains(&name) {
            continue;
        }
        let (left, right) = (read(&case.left), read(&case.right));
        for (left, right) in [(&left, &right), (&right, &left)] {
            if equal(left, right) != case.equal {
                mismatches.push(format!("{name}: equality"));
            }
        }
        if matches(&left, &right) != case.left_matches_right {
            mismatches.push(format!("{name}: match"));
        }
    }
    assert!(mismatches.is_empty(), "{mismatches:#?}");
}

#[test]
fn numbers_compare_by_kind_and_value_and_each_nan_is_the_same_nan() {
    let cases = [
        (Tag::Float(0x7fc0_0000), Tag::Float(0xffa0_0001), true),
        (
            Tag::Double(0x7ff8_0000_0000_0000),
            Tag::Double(0xfff4_0000_0000_0001),
            true,
        ),
        (
            Tag::Float(1.5f32.to_bits()),
            Tag::Float(1.5f32.to_bits()),
            true,
        ),
        (
            Tag::Float(1.0f32.to_bits()),
            Tag::Double(1.0f64.to_bits()),
            false,
        ),
        (
            Tag::Float(0x7fc0_0000),
            Tag::Double(0x7ff8_0000_0000_0000),
            false,
        ),
        (Tag::Int(1), Tag::Byte(1), false),
    ];
    for (left, right, expected) in cases {
        let wrapped = [
            (left.clone(), right.clone()),
            (
                Tag::List(vec![left.clone()]),
                Tag::List(vec![right.clone()]),
            ),
            (
                Tag::Compound(vec![("v".to_owned(), left)]),
                Tag::Compound(vec![("v".to_owned(), right)]),
            ),
        ];
        for (left, right) in wrapped {
            assert_eq!(equal(&left, &right), expected, "{left:?} and {right:?}");
            if expected {
                assert!(same_hash(&left, &right), "{left:?} and {right:?}");
            }
        }
    }
}

fn same_bytes(left: &[u8], right: &[u8], compare: &mut Compare) -> bool {
    let read = |mut bytes| NetworkTag::read(&mut bytes, &mut Budget::unlimited()).unwrap();
    same_value(read(left).tag(), read(right).tag(), compare)
}

fn encoded_equal(name: &str, left: &[u8], right: &[u8], expected: bool) {
    let mut compare = Compare::default();
    same_bytes(left, right, &mut compare);
    same_bytes(right, left, &mut compare);
    let warm = allocations();
    assert_eq!(same_bytes(left, right, &mut compare), expected, "{name}");
    assert_eq!(same_bytes(right, left, &mut compare), expected, "{name}");
    assert_eq!(allocations(), warm, "{name}");
}

#[test]
fn encoded_values_compare_as_the_game_does_and_a_warm_compare_allocates_nothing() {
    let fixture: Binary = fixture("nbt-binary.json");
    for case in fixture.comparisons {
        let (left, right) = (unhex(&case.left), unhex(&case.right));
        encoded_equal(&case.name, &left, &right, case.equal);
    }
    let cases = [
        ("last value", "0100016101 0100016102", "0100016102", true),
        ("first value", "0100016101 0100016102", "0100016101", false),
        (
            "two forms",
            "010002c1a101 0100016202",
            "0100016202 0100016101",
            true,
        ),
        (
            "nested order",
            "0a00017a 0100016101 0100016202 00",
            "0a00017a 0100016202 0100016101 00",
            true,
        ),
        (
            "same malformed",
            "01000180 01 0100016102",
            "0100016102 01000180 01",
            true,
        ),
        (
            "other malformed",
            "01000180 01 0100016102",
            "0100016102 01000181 01",
            false,
        ),
        (
            "malformed and text",
            "010002c341 01 0100016102",
            "0100016102 010001c3 01",
            false,
        ),
        (
            "other value after an empty compound list",
            "0900016c0a00000000 0a00016300 0100017801",
            "0900016c0a00000000 0a00016300 0100017802",
            false,
        ),
        (
            "nested value after an empty compound list",
            "0900016c0a00000000 0a000163 0100017801 00 0100017a01",
            "0100017a01 0900016c0000000000 0a000163 0100017801 00",
            true,
        ),
        (
            "order around an empty compound list",
            "0900016c0a00000000 0100017801",
            "0100017801 0900016c0a00000000",
            true,
        ),
        (
            "order around empty lists of other kinds",
            "0900016c0900000000 0900016d0800000000 0900016e0b00000000 0a00016300 0100017801",
            "0a00016300 0100017801 0900016e0000000000 0900016d0000000000 0900016c0000000000",
            true,
        ),
        (
            "other value after lists of containers",
            "0900016c0900000001 0a00000000 0900016d0700000001 00000000 0a00016300 0100017801",
            "0900016c0900000001 0a00000000 0900016d0700000001 00000000 0a00016300 0100017802",
            false,
        ),
    ];
    for (name, left, right, expected) in cases {
        let compound = |entries: &str| unhex(&format!("0a{}00", entries.replace(' ', "")));
        encoded_equal(name, &compound(left), &compound(right), expected);
    }
}
