use mcrs_minecraft_fixtures::unhex;

use crate::support::{Tag, double_from_code, float_from_code, merge, positive_zero, write_network};

#[test]
fn a_negative_zero_is_never_written() {
    assert_eq!(float_from_code(-0.0), Tag::Float(0));
    assert_eq!(double_from_code(-0.0), Tag::Double(0));
    let written = write_network(&Tag::List(vec![Tag::Float(0x8000_0000)]));
    assert_eq!(written, Ok(unhex("09050000000100000000")));
    let written = write_network(&Tag::Double(0x8000_0000_0000_0000));
    assert_eq!(written, Ok(unhex("060000000000000000")));
}

fn compound(entries: Vec<(&str, Tag)>) -> Tag {
    Tag::Compound(
        entries
            .into_iter()
            .map(|(key, value)| (key.to_owned(), value))
            .collect(),
    )
}

#[test]
fn loot_mod_049_compound_merge_merges_compounds_and_copies_other_values() {
    let target = compound(vec![
        ("a", compound(vec![("x", Tag::Int(1)), ("y", Tag::Int(2))])),
        ("b", Tag::Int(1)),
        ("c", Tag::Int(5)),
        ("f", compound(vec![("k", Tag::Int(1))])),
    ]);
    let nested = compound(vec![("q", Tag::Int(1))]);
    let source = compound(vec![
        ("a", compound(vec![("y", Tag::Int(3)), ("z", Tag::Int(4))])),
        ("b", compound(vec![("n", nested.clone())])),
        ("d", Tag::List(vec![Tag::Int(1)])),
        ("f", Tag::Int(2)),
        ("e", compound(vec![("p", nested.clone())])),
    ]);
    let expected = compound(vec![
        (
            "a",
            compound(vec![
                ("x", Tag::Int(1)),
                ("y", Tag::Int(3)),
                ("z", Tag::Int(4)),
            ]),
        ),
        ("b", compound(vec![("n", nested.clone())])),
        ("c", Tag::Int(5)),
        ("f", Tag::Int(2)),
        ("d", Tag::List(vec![Tag::Int(1)])),
        ("e", compound(vec![("p", nested)])),
    ]);
    assert_eq!(merge(&target, &source), expected);
}

#[test]
fn the_positive_zero_pass_changes_each_negative_zero_and_keeps_the_rest() {
    let cases = [
        ("0a05000161 80000000 00", "0a05000161 00000000 00"),
        (
            "0a06000161 8000000000000000 00",
            "0a06000161 0000000000000000 00",
        ),
        ("05 80000000", "05 00000000"),
        (
            "0a0900016c 05 00000002 3f800000 80000000 00",
            "0a0900016c 05 00000002 3f800000 00000000 00",
        ),
        (
            "0a0a000163 05000166 80000000 0000",
            "0a0a000163 05000166 00000000 0000",
        ),
        (
            "090a00000002 00 06000164 8000000000000000 00",
            "090a00000002 00 06000164 0000000000000000 00",
        ),
        ("0a03000169 80000000 00", "0a03000169 80000000 00"),
        (
            "0a0400016c 8000000000000000 00",
            "0a0400016c 8000000000000000 00",
        ),
        ("0a08000173 0004 80000000 00", "0a08000173 0004 80000000 00"),
        (
            "0a0b000161 00000001 80000000 00",
            "0a0b000161 00000001 80000000 00",
        ),
        ("0a0500016e 80000001 00", "0a0500016e 80000001 00"),
    ];
    for (input, expected) in cases {
        let mut bytes = unhex(&input.replace(' ', ""));
        assert!(positive_zero(&mut bytes), "{input}");
        assert_eq!(bytes, unhex(&expected.replace(' ', "")), "{input}");
    }
    assert!(!positive_zero(&mut unhex("0a050001618000")));
}
