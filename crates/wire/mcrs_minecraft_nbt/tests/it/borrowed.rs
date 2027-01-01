use std::borrow::Cow;

use mcrs_minecraft_fixtures::unhex;
use mcrs_minecraft_nbt::unite_repeated_keys;
use mcrs_minecraft_nbt::{
    Budget, COMPONENT_QUOTA, Content, EncodedTag, Index, Kind, MalformedString, NetworkTag,
    ReadError, StringPlace, TagView,
};
use mcrs_test_alloc::allocations;

use crate::file::SKIP_DEVIATIONS;
use crate::network::{Binary, units};
use crate::support::{Tag, fixture, from_crate, write_network};

const LATER: &[&str] = &["byte array above the quota", "float signalling nan"];

const REPLACED_SURROGATES: &[(&str, &str, &str)] = &[
    ("string with a lone high surrogate", "fffd", "080003efbfbd"),
    ("string with a lone low surrogate", "fffd", "080003efbfbd"),
    (
        "string with reversed surrogates",
        "fffdfffd",
        "080006efbfbdefbfbd",
    ),
];

fn read(mut input: &[u8]) -> Result<(Option<NetworkTag<'_>>, usize), ReadError> {
    let tag = NetworkTag::read_optional(&mut input, &mut Budget::unlimited())?;
    Ok((tag, input.len()))
}

fn view_tree(view: TagView<'_, '_>) -> Result<Tag, MalformedString> {
    Ok(match view.content() {
        Content::Byte(value) => Tag::Byte(value),
        Content::Short(value) => Tag::Short(value),
        Content::Int(value) => Tag::Int(value),
        Content::Long(value) => Tag::Long(value),
        Content::Float(value) => Tag::Float(value.to_bits()),
        Content::Double(value) => Tag::Double(value.to_bits()),
        Content::String(value) => Tag::String(value.to_str()?.into_owned()),
        Content::List(list) => {
            let elements: Result<Vec<_>, _> = list.iter().map(view_tree).collect();
            Tag::List(elements?)
        }
        Content::Compound(compound) => {
            let mut entries = Vec::new();
            for entry in compound.entries() {
                let key = entry.key().to_str()?.into_owned();
                entries.push((key, view_tree(entry.value())?));
            }
            let entries = unite_repeated_keys(entries);
            for (key, value) in &entries {
                assert_eq!(
                    view_tree(compound.get(key).expect("a key of the compound"))?,
                    *value,
                    "get {key:?}"
                );
            }
            assert!(compound.get("a key that no case has").is_none());
            Tag::Compound(entries)
        }
        Content::ByteArray(value) => Tag::ByteArray(value.to_vec()),
        Content::IntArray(value) => Tag::IntArray(value.iter().collect()),
        Content::LongArray(value) => Tag::LongArray(value.iter().collect()),
    })
}

#[test]
fn each_network_case_of_the_fixture_reads_the_same_through_a_tag_and_a_view() {
    let fixture: Binary = fixture("nbt-binary.json");
    let mut index = Index::default();
    for case in &fixture.network {
        let name = case.name.as_str();
        if LATER.contains(&name) {
            continue;
        }
        let input = case.bytes();
        let tree = read(&input).ok().and_then(|(tag, rest)| {
            let tree = match tag {
                Some(tag) => Some(from_crate(
                    mcrs_minecraft_nbt::Tag::from_encoded(tag.tag())
                        .ok()?
                        .view(),
                )),
                None => None,
            };
            Some((tag, tree, rest))
        });
        if case.result == "refused" {
            assert!(tree.is_none(), "{name}");
            continue;
        }
        let (tag, tree, rest) = tree.unwrap_or_else(|| panic!("{name}: refused"));
        assert_eq!(rest, case.rest, "{name}");
        assert_eq!(tag.is_none(), case.result == "absent", "{name}");
        let (Some(tag), Some(tree)) = (tag, tree) else {
            continue;
        };
        assert_eq!(tag.as_bytes(), &input[..input.len() - rest], "{name}");
        let replaced = REPLACED_SURROGATES.iter().find(|(case, ..)| *case == name);
        let expected_units = replaced
            .map(|&(_, units, _)| units)
            .or(case.units.as_deref());
        if let Some(expected) = expected_units {
            assert_eq!(units(&tree), expected, "{name}");
        }
        let written = replaced
            .map(|&(.., written)| written)
            .or(case.written.as_deref());
        if let (Some(written), None) = (written, case.zeros) {
            assert_eq!(write_network(&tree), Ok(unhex(written)), "{name}");
        }
        let mut again = input.as_slice();
        let (same, view) = TagView::read(&mut again, &mut Budget::unlimited(), &mut index).unwrap();
        assert_eq!(same.as_bytes(), tag.as_bytes(), "{name}");
        assert_eq!(view_tree(view), Ok(tree), "{name}");
    }
}

#[derive(serde::Deserialize)]
struct Saved {
    saved: Vec<SavedCase>,
}

#[derive(serde::Deserialize)]
struct SavedCase {
    name: String,
    input: String,
    result: String,
    skipped: String,
}

#[test]
fn each_saved_case_of_the_fixture_reads_as_a_skip_and_converts_as_a_read() {
    let fixture: Saved = fixture("nbt-binary.json");
    for case in &fixture.saved {
        let name = case.name.as_str();
        let input = unhex(&case.input);
        let read = EncodedTag::read_file(&mut input.as_slice(), &mut Budget::unlimited());
        let another_root = input.first() != Some(&Kind::Compound.id());
        let skips = SKIP_DEVIATIONS
            .iter()
            .find(|(deviation, _)| *deviation == name)
            .map_or(case.skipped == "accepted", |(_, ours)| ours.is_some());
        let checked = skips && !another_root;
        assert_eq!(read.is_ok(), checked, "{name}: {read:?}");
        let converted =
            read.is_ok_and(|(_, tag)| mcrs_minecraft_nbt::Tag::from_encoded(tag).is_ok());
        assert_eq!(converted, case.result == "accepted", "{name}");
    }
}

#[test]
fn an_empty_list_has_no_index_entry_before_a_sibling_container() {
    for element in ["00", "ff"] {
        let input = unhex(&format!(
            "0a09000161{element}000000000a00016203000163000000010000"
        ));
        let mut index = Index::default();
        let (_, view) =
            TagView::read(&mut input.as_slice(), &mut Budget::unlimited(), &mut index).unwrap();
        let entries = view.as_compound().unwrap();
        let expected = Tag::Compound(vec![
            ("a".to_owned(), Tag::List(Vec::new())),
            (
                "b".to_owned(),
                Tag::Compound(vec![("c".to_owned(), Tag::Int(1))]),
            ),
        ]);
        assert_eq!(view_tree(view), Ok(expected), "{element}");
        assert_eq!(entries.entries().count(), 2);

        let lists = unhex(
            &format!("090900000002{element}000000000a000000010100016107 00").replace(' ', ""),
        );
        let (_, view) =
            TagView::read(&mut lists.as_slice(), &mut Budget::unlimited(), &mut index).unwrap();
        let expected = Tag::List(vec![
            Tag::List(Vec::new()),
            Tag::List(vec![Tag::Compound(vec![("a".to_owned(), Tag::Byte(7))])]),
        ]);
        assert_eq!(view_tree(view), Ok(expected), "{element}");
    }
}

#[test]
fn a_string_compares_without_a_decode_as_its_text_does() {
    let cases: [(&[u8], &str, bool); 8] = [
        (b"ab", "ab", true),
        (b"ab", "ac", false),
        (&[0xC1, 0xA1], "a", true),
        (&[0xC0, 0x80], "\0", true),
        (&[0xED, 0xA0, 0xBD, 0xED, 0xB8, 0x80], "\u{1F600}", true),
        (&[0xF0, 0x9F, 0x98, 0x80], "\u{1F600}", false),
        (&[0xC1, 0xA1], "ab", false),
        (&[0x80], "\u{80}", false),
    ];
    for (bytes, text, equal) in cases {
        let mut input = vec![8, 0, bytes.len() as u8];
        input.extend(bytes);
        let (tag, _) = read(&input).unwrap();
        let string = tag.unwrap().tag().as_str().unwrap();
        assert_eq!(string == *text, equal, "{bytes:02x?} {text:?}");
    }
}

fn entry(kind: u8, key: &str, payload: &[u8]) -> Vec<u8> {
    let length = (key.len() as u16).to_be_bytes();
    [&[kind][..], &length, key.as_bytes(), payload].concat()
}

#[test]
fn a_read_charges_its_budget_and_stops_above_it() {
    let example = unhex("0a07000161000000030000000 0".replace(' ', "").as_str());
    let mut budget = Budget {
        bytes: 100,
        tags: 10,
    };
    NetworkTag::read(&mut example.as_slice(), &mut budget).unwrap();
    assert_eq!(budget, Budget { bytes: 93, tags: 8 });

    let limits = Budget {
        bytes: 2_097_152,
        ..Budget::default()
    };
    let byte_array = |length: i32, data: usize| {
        let mut input = vec![7];
        input.extend(length.to_be_bytes());
        input.resize(input.len() + data, 0);
        input
    };
    let byte_list = |length: i32| {
        let mut input = vec![9, 1];
        input.extend(length.to_be_bytes());
        input.resize(input.len() + length as usize, 0);
        input
    };
    let mut compounds = vec![9, 10];
    compounds.extend(600_000_i32.to_be_bytes());
    compounds.resize(compounds.len() + 600_000, 0);
    let mut int_array = vec![11];
    int_array.extend(i32::MAX.to_be_bytes());
    let cases = [
        ("NBQ-VEC-001", byte_array(2_097_152, 2_097_152), Ok(())),
        (
            "NBQ-VEC-002",
            byte_array(2_097_153, 0),
            Err(ReadError::UnexpectedEnd),
        ),
        ("NBQ-VEC-003", int_array, Err(ReadError::UnexpectedEnd)),
        ("NBQ-VEC-004", compounds, Err(ReadError::Budget)),
        ("NBQ-VEC-005", byte_list(262_143), Ok(())),
        ("NBQ-VEC-006", byte_list(262_144), Err(ReadError::Budget)),
    ];
    let mut index = Index::default();
    for (id, input, expected) in cases {
        let plain = NetworkTag::read(&mut input.as_slice(), &mut limits.clone()).map(drop);
        assert_eq!(plain, expected, "{id}");
        let indexed =
            TagView::read(&mut input.as_slice(), &mut limits.clone(), &mut index).map(drop);
        assert_eq!(indexed, expected, "{id} with an index");
    }
}

#[test]
fn a_view_gives_a_positive_zero_and_a_canonical_copy_has_one() {
    let mut input = vec![10];
    input.extend(entry(5, "f", &(-0.0_f32).to_be_bytes()));
    input.extend(entry(6, "d", &(-0.0_f64).to_be_bytes()));
    input.extend(entry(
        9,
        "l",
        &[
            &[5, 0, 0, 0, 2][..],
            &(-0.0_f32).to_be_bytes(),
            &[0x80, 0, 0, 1],
        ]
        .concat(),
    ));
    input.push(0);
    let (tag, _) = read(&input).unwrap();
    let tag = tag.unwrap().tag();

    let mut kept = Vec::new();
    tag.write(&mut kept);
    assert_eq!(kept, input);

    let mut canonical = Vec::new();
    tag.write_canonical(&mut canonical);
    let mut expected = vec![10];
    expected.extend(entry(5, "f", &[0; 4]));
    expected.extend(entry(6, "d", &[0; 8]));
    expected.extend(entry(9, "l", &[5, 0, 0, 0, 2, 0, 0, 0, 0, 0x80, 0, 0, 1]));
    expected.push(0);
    assert_eq!(canonical, expected);

    let mut index = Index::default();
    let view = TagView::of(tag, &mut Budget::unlimited(), &mut index).unwrap();
    let compound = view.as_compound().unwrap();
    let bits = |key| match compound.get(key).unwrap().content() {
        Content::Float(value) => u64::from(value.to_bits()),
        Content::Double(value) => value.to_bits(),
        other => panic!("{other:?}"),
    };
    assert_eq!([bits("f"), bits("d")], [0, 0]);
}

#[test]
fn each_string_of_a_tag_is_visited_in_the_order_of_the_bytes() {
    let mut input = vec![10];
    input.extend(entry(8, "a", &[0, 1, b'b']));
    input.extend(entry(9, "c", &[8, 0, 0, 0, 1, 0, 1, b'd']));
    input.push(0);
    let (tag, _) = read(&input).unwrap();
    let mut seen = Vec::new();
    tag.unwrap().tag().visit_strings(|place, string| {
        seen.push((place, string.as_bytes().to_vec()));
    });
    assert_eq!(
        seen,
        [
            (StringPlace::Key, b"a".to_vec()),
            (StringPlace::Value, b"b".to_vec()),
            (StringPlace::Key, b"c".to_vec()),
            (StringPlace::Value, b"d".to_vec()),
        ]
    );
}

#[test]
fn the_levels_of_a_tag_count_each_list_and_compound() {
    for (input, levels) in [("0100", 0), ("0a00", 1), ("0a090001610a000000010000", 3)] {
        let input = unhex(input);
        let (tag, _) = read(&input).unwrap();
        assert_eq!(tag.unwrap().tag().levels(), levels);
    }
}

fn chunk() -> Vec<u8> {
    let mut section = Vec::new();
    section.extend(entry(1, "Y", &[0]));
    let mut states = entry(12, "data", &[&[0, 0, 1, 0][..], &[0; 2048]].concat());
    let mut name = entry(8, "Name", &[0, 15]);
    name.extend(b"minecraft:stone");
    name.push(0);
    states.extend(entry(
        9,
        "palette",
        &[&[10, 0, 0, 0, 1][..], &name].concat(),
    ));
    states.push(0);
    section.extend(entry(10, "block_states", &states));
    section.push(0);
    let sections = [&[10, 0, 0, 0, 24][..], &section.repeat(24)].concat();
    let mut input = vec![10];
    input.extend(entry(3, "DataVersion", &[0; 4]));
    input.extend(entry(9, "sections", &sections));
    input.push(0);
    input
}

fn walk(view: TagView<'_, '_>) -> usize {
    match view.content() {
        Content::Compound(compound) => compound
            .entries()
            .map(|entry| usize::from(entry.key().to_str().is_ok()) + walk(entry.value()))
            .sum(),
        Content::List(list) => list.iter().map(walk).sum(),
        Content::String(string) => usize::from(matches!(string.to_str(), Ok(Cow::Borrowed(_)))),
        Content::LongArray(longs) => longs.iter().count(),
        _ => 1,
    }
}

#[test]
fn a_read_and_a_walk_with_a_warm_index_do_not_allocate() {
    let chunk = chunk();
    let mut declared = vec![9, 10];
    declared.extend(i32::MAX.to_be_bytes());
    let mut index = Index::default();
    TagView::read(&mut chunk.as_slice(), &mut Budget::unlimited(), &mut index).unwrap();

    let before = allocations();
    NetworkTag::read(&mut chunk.as_slice(), &mut Budget::default()).unwrap();
    assert!(NetworkTag::read(&mut declared.as_slice(), &mut Budget::default()).is_err());
    assert!(TagView::read(&mut declared.as_slice(), &mut Budget::default(), &mut index).is_err());
    let (_, view) =
        TagView::read(&mut chunk.as_slice(), &mut Budget::default(), &mut index).unwrap();
    let walked = walk(view);
    let compound = view.as_compound().unwrap();
    assert!(compound.get("sections").is_some());
    assert!(compound.get("absent").is_none());
    assert_eq!(allocations() - before, 0);
    assert!(walked > 24 * 256);

    let decoded = [8, 0, 2, 0xC0, 0x80];
    let (tag, _) = read(&decoded).unwrap();
    let string = tag.unwrap().tag().as_str().unwrap();
    let before = allocations();
    assert!(string == *"\0");
    assert_eq!(allocations() - before, 0);
    assert_eq!(string.to_str().as_deref(), Ok("\0"));
    assert_eq!(allocations() - before, 1);
}

#[test]
fn a_string_is_appended_to_the_lent_text_and_a_malformed_one_leaves_it() {
    let cases: &[(&[u8], Result<&str, MalformedString>)] = &[
        (b"oak", Ok("<oak")),
        ("\u{e9}".as_bytes(), Ok("<\u{e9}")),
        (&[0xC0, 0x80], Ok("<\0")),
        (&[0xED, 0xA0, 0xBD, 0xED, 0xB8, 0x80], Ok("<\u{1f600}")),
        (&[0xC0, 0x80, 0xF0, 0x9F, 0x98, 0x80], Err(MalformedString)),
    ];
    let mut text = String::with_capacity(16);
    for &(bytes, expected) in cases {
        let mut input = vec![8];
        input.extend((bytes.len() as u16).to_be_bytes());
        input.extend_from_slice(bytes);
        let (tag, _) = read(&input).unwrap();
        let string = tag.unwrap().tag().as_str().unwrap();
        text.clear();
        text.push('<');

        let before = allocations();
        let appended = string.decode_into(&mut text);
        assert_eq!(allocations() - before, 0);

        assert_eq!(appended.map(|()| text.as_str()), expected);
        assert_eq!(appended.err(), string.to_str().err());
        if appended.is_err() {
            assert_eq!(text, "<");
        }
    }
}

#[test]
fn a_list_above_the_budget_puts_no_entry_in_the_index() {
    const ELEMENTS: i32 = 300_000;
    let mut input = vec![9, 10];
    input.extend(ELEMENTS.to_be_bytes());
    input.resize(input.len() + ELEMENTS as usize, 0);
    let mut index = Index::default();

    let before = allocations();
    let read = TagView::read(&mut input.as_slice(), &mut Budget::default(), &mut index).map(drop);

    assert_eq!(allocations() - before, 0);
    assert_eq!(read, Err(ReadError::Budget));
}

#[test]
fn a_byte_above_ascii_at_any_position_of_a_string_is_not_borrowed_as_text() {
    for length in 0..=40u8 {
        let mut bytes = vec![8, 0, length];
        bytes.extend(std::iter::repeat_n(b'a', length.into()));
        let (tag, _) = read(&bytes).unwrap();
        let text = tag.unwrap().tag().as_str().unwrap().to_str();
        assert!(matches!(text, Ok(Cow::Borrowed(_))), "{length}");
        for at in 3..bytes.len() {
            let mut bytes = bytes.clone();
            bytes[at] = 0x80;
            let (tag, _) = read(&bytes).unwrap();
            let text = tag.unwrap().tag().as_str().unwrap().to_str();
            assert!(text.is_err(), "{length} {at}");
        }
    }
}

#[test]
fn each_network_case_of_the_fixture_has_the_charge_of_the_game() {
    let fixture: Binary = fixture("nbt-binary.json");
    for case in &fixture.network {
        let name = case.name.as_str();
        let input = case.bytes();
        let Ok((Some(tag), _)) = read(&input) else {
            continue;
        };
        let fits = |quota: usize| tag.tag().component_charge_fits(quota as u64);
        let before = allocations();
        let within = fits(COMPONENT_QUOTA as usize);
        assert_eq!(allocations(), before, "{name}");
        match case.charge {
            Some(charge) => {
                assert_eq!(within, Ok(true), "{name}");
                assert_eq!(fits(charge), Ok(true), "{name}");
                assert_eq!(fits(charge - 1), Ok(false), "{name}");
            }
            None if case.zeros.is_some() => assert_eq!(within, Ok(false), "{name}"),
            None => assert_eq!(within, Err(MalformedString), "{name}"),
        }
    }
}

#[test]
fn a_repeated_key_near_the_quota_counts_one_time_whatever_its_form() {
    let entry = |key: &[u8]| [&[1, 0, key.len() as u8][..], key, &[1]].concat();
    let cases: [(&str, [&[u8]; 3], usize, bool); 5] = [
        ("three keys", [b"b", b"c", b"d"], 2_096_789, true),
        ("three keys above", [b"b", b"c", b"d"], 2_096_790, false),
        ("one repeated key", [b"b", b"c", b"b"], 2_096_825, true),
        ("one repeated above", [b"b", b"c", b"b"], 2_096_826, false),
        ("two forms", [b"a", b"c", &[0xC1, 0xA1]], 2_096_825, true),
    ];
    for (name, keys, zeros, expected) in cases {
        let mut input = vec![10, 7, 0, 1, b'z'];
        input.extend((zeros as i32).to_be_bytes());
        input.resize(input.len() + zeros, 0);
        for key in keys {
            input.extend(entry(key));
        }
        input.push(0);
        let (tag, _) = read(&input).unwrap();
        let fits = tag.unwrap().tag().component_charge_fits(COMPONENT_QUOTA);
        assert_eq!(fits, Ok(expected), "{name}");
    }
}
