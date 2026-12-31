use mcrs_minecraft_fixtures::unhex;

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
