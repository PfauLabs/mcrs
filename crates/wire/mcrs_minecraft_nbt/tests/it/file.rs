use mcrs_minecraft_fixtures::unhex;

use serde::Deserialize;

use crate::support::{Fault, Tag, fixture, read_file, skip_file, write_file, write_network};

const PENDING: &[&str] = &["root name that is not modified UTF-8"];

pub(crate) const SKIP_DEVIATIONS: &[(&str, Option<usize>)] = &[
    ("list with a negative length", None),
    ("list of end with a length", None),
    ("array with a negative length", None),
    ("empty list of an unknown kind", Some(0)),
];

#[derive(Deserialize)]
struct Binary {
    saved: Vec<Saved>,
}

#[derive(Deserialize)]
struct Saved {
    name: String,
    input: String,
    result: String,
    written: Option<String>,
    #[serde(default)]
    rest: usize,
    skipped: String,
    #[serde(default)]
    skipped_rest: usize,
}

#[test]
fn each_file_case_of_the_fixture_reads_writes_and_skips_as_the_game_does() {
    let fixture: Binary = fixture("nbt-binary.json");
    let mut mismatches = Vec::new();
    for case in &fixture.saved {
        let name = case.name.as_str();
        if PENDING.contains(&name) {
            continue;
        }
        let input = unhex(&case.input);
        match (case.result.as_str(), read_file(&input)) {
            ("refused", Ok(read)) => mismatches.push(format!("{name}: accepted {read:?}")),
            ("refused", Err(_)) => {}
            (_, Err(fault)) => mismatches.push(format!("{name}: refused with {fault:?}")),
            (_, Ok((root, rest))) => {
                let written = write_file("", &root).unwrap();
                if Some(&written) != case.written.as_deref().map(unhex).as_ref() {
                    mismatches.push(format!("{name}: wrote {written:02x?}"));
                }
                if rest != case.rest {
                    mismatches.push(format!("{name}: {rest} left"));
                }
            }
        }
        if !case.input.starts_with("0a") {
            continue;
        }
        let skipped = skip_file(&input);
        let expected = SKIP_DEVIATIONS
            .iter()
            .find(|(deviation, _)| *deviation == name)
            .map_or_else(
                || (case.skipped == "accepted").then_some(case.skipped_rest),
                |(_, ours)| *ours,
            );
        if skipped != expected {
            mismatches.push(format!("{name}: skip gave {skipped:?}"));
        }
    }
    assert!(mismatches.is_empty(), "{mismatches:#?}");
}

#[test]
fn a_file_has_the_name_of_its_root_between_the_kind_and_the_entries() {
    let root = Tag::Compound(vec![("a".to_owned(), Tag::Byte(1))]);
    assert_eq!(write_file("", &root), Ok(unhex("0a0000010001610100")));
    assert_eq!(write_file("hi", &root), Ok(unhex("0a00026869010001610100")));
    assert_eq!(write_network(&root), Ok(unhex("0a010001610100")));
    assert_eq!(read_file(&unhex("0a00026869010001610100")), Ok((root, 0)));
}

#[test]
fn a_file_root_must_be_a_compound() {
    for input in ["00", "03000000000001", "0903000000000000"] {
        assert_eq!(read_file(&unhex(input)), Err(Fault::RootKind), "{input}");
    }
}
