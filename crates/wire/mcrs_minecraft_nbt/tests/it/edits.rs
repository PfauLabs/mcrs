use mcrs_minecraft_nbt::{Compound, Kind, Number, Tag, TagRef, unite_repeated_keys};
use mcrs_minecraft_wire::Decode;

fn numbers(entries: &[(&str, i32)]) -> Compound {
    entries
        .iter()
        .map(|&(key, value)| (key, Tag::Int(value)))
        .collect()
}

fn entries(compound: &Compound) -> Vec<(String, Tag)> {
    compound
        .iter()
        .map(|(key, tag)| (key.to_string(), tag.to_tag()))
        .collect()
}

fn read(bytes: &[u8]) -> Tag {
    Tag::decode(&mut { bytes }).unwrap()
}

#[test]
fn each_edit_of_a_compound_gives_the_entries_and_their_order() {
    type Edit = fn(&mut Compound) -> Option<Tag>;
    type Expected = (Option<i32>, &'static [(&'static str, i32)]);
    let cases: &[(&str, Edit, Expected)] = &[
        (
            "insert of a present key keeps its place",
            |tag| tag.insert("a", 9),
            (Some(1), &[("a", 9), ("", 2), ("c", 3)]),
        ),
        (
            "insert of an absent key goes to the end",
            |tag| tag.insert("d", 4),
            (None, &[("a", 1), ("", 2), ("c", 3), ("d", 4)]),
        ),
        (
            "insert of the empty key replaces it",
            |tag| tag.insert("", 8),
            (Some(2), &[("a", 1), ("", 8), ("c", 3)]),
        ),
        (
            "remove keeps the order of the rest",
            |tag| tag.remove("a"),
            (Some(1), &[("", 2), ("c", 3)]),
        ),
        (
            "remove of an absent key",
            |tag| tag.remove("d"),
            (None, &[("a", 1), ("", 2), ("c", 3)]),
        ),
        (
            "retain edits the values that it keeps",
            |tag| {
                tag.retain(|key, value| {
                    *value = Tag::Int(5);
                    !key.is_empty()
                });
                None
            },
            (None, &[("a", 5), ("c", 5)]),
        ),
        (
            "rename_keys to a later key keeps the first place and the last value",
            |tag| {
                tag.rename_keys(|key, _| (key == "a").then(|| "c".into()));
                None
            },
            (None, &[("c", 3), ("", 2)]),
        ),
        (
            "rename_keys to an earlier key keeps the first place and the last value",
            |tag| {
                tag.rename_keys(|key, _| (key == "c").then(|| "a".into()));
                None
            },
            (None, &[("a", 3), ("", 2)]),
        ),
        (
            "rename_keys can exchange two keys",
            |tag| {
                tag.rename_keys(|key, _| match key {
                    "a" => Some("c".into()),
                    "c" => Some("a".into()),
                    _ => None,
                });
                None
            },
            (None, &[("c", 1), ("", 2), ("a", 3)]),
        ),
        (
            "extend replaces a held key in its place",
            |tag| {
                tag.extend([("c", 6.into()), ("d", 4.into()), ("c", 7.into())]);
                None
            },
            (None, &[("a", 1), ("", 2), ("c", 7), ("d", 4)]),
        ),
    ];
    for (name, edit, (result, expected)) in cases {
        let mut tag = numbers(&[("a", 1), ("", 2), ("c", 3)]);
        assert_eq!(edit(&mut tag), result.map(Tag::Int), "{name}");
        assert_eq!(entries(&tag), entries(&numbers(expected)), "{name}");
    }
}

#[test]
fn a_repeated_key_keeps_its_first_place_and_its_last_value() {
    let input = b"\x0a\x01\0\x01a\x01\x01\0\0\x02\x01\0\x01b\x03\x01\0\x01a\x04\x01\0\0\x05\0";
    let Tag::Compound(tag) = read(input) else {
        panic!("a compound");
    };
    let expected = [("a", 4_i8), ("", 5), ("b", 3)].map(|(key, value)| (key.into(), value.into()));
    assert_eq!(entries(&tag), expected);

    for wide in [16_usize, 17, 4096] {
        let twice = (0..2 * wide).map(|at| (at % wide, at)).collect();
        let expected: Vec<_> = (0..wide).map(|key| (key, key + wide)).collect();
        assert_eq!(unite_repeated_keys(twice), expected, "{wide}");
    }
}

#[test]
fn a_mixed_list_writes_wrappers_and_reads_the_elements_back() {
    let wrapper = Tag::Compound(numbers(&[("", 1)]));
    let compound = Tag::Compound(numbers(&[("a", 1)]));
    let cases = [
        (vec![], None),
        (vec![1_i8.into(), 2_i8.into()], Some(Kind::Byte)),
        (vec![1_i8.into(), "x".into()], Some(Kind::Compound)),
        (vec![1_i8.into(), compound.clone()], Some(Kind::Compound)),
        (vec![compound, wrapper], Some(Kind::Compound)),
    ];
    for (items, element) in cases {
        let list = Tag::from(items.clone());
        let mut bytes = Vec::new();
        list.write(&mut bytes).unwrap();
        assert_eq!(bytes.get(1).copied().and_then(Kind::from_id), element);
        let TagRef::List(held) = list.view() else {
            panic!("a list");
        };
        let elements: Vec<_> = held.iter().map(TagRef::to_tag).collect();
        assert_eq!(elements, items);
        assert_eq!(read(&bytes), list);
    }
}

#[test]
fn the_order_of_the_keys_does_not_change_a_comparison_of_values() {
    let forward = numbers(&[("a", 1), ("b", 2), ("", 3)]);
    let cases = [
        (numbers(&[("", 3), ("b", 2), ("a", 1)]), true),
        (numbers(&[("", 3), ("b", 2), ("a", 2)]), false),
        (numbers(&[("a", 1), ("b", 2)]), false),
        (numbers(&[("a", 1), ("b", 2), ("c", 3)]), false),
    ];
    for (other, same) in cases {
        assert_eq!(forward == other, same, "{other:?}");
        let nested = |tag: &Compound| Tag::from(vec![Tag::from(tag.clone())]);
        assert_eq!(nested(&forward) == nested(&other), same);
    }
}

#[test]
fn a_list_keeps_each_edit_in_any_order_of_the_edits() {
    let compound = |value: i32| Tag::from(numbers(&[("a", value)]));
    let mut bytes = Vec::new();
    let read_list = (0..100).map(compound).collect::<Vec<_>>();
    Tag::from(read_list).write(&mut bytes).unwrap();
    for edits in [1, 32, 33, 100] {
        let mut tag = read(&bytes);
        let list = tag.as_list_mut().unwrap();
        for index in (100 - edits..100).rev() {
            *list.get_mut(index).unwrap() = compound(-1);
        }
        assert_eq!(list.get_mut(100), None);
        let expected = (0..100).map(|at| compound(if at < 100 - edits { at as i32 } else { -1 }));
        let expected = Tag::from(expected.collect::<Vec<_>>());
        let mut written = Vec::new();
        tag.write(&mut written).unwrap();
        assert_eq!((&tag, &read(&written)), (&expected, &expected), "{edits}");
    }
}

#[test]
fn each_form_of_a_negative_zero_is_zero() {
    let cases = [
        (Tag::Float(-0.0), TagRef::Float(-0.0), Tag::Float(0.0)),
        (Tag::Double(-0.0), TagRef::Double(-0.0), Tag::Double(0.0)),
    ];
    for (tag, borrowed, zero) in cases {
        let mut bytes = Vec::new();
        borrowed.write(&mut bytes).unwrap();
        let read = read(&bytes);
        assert_eq!(
            (&read, tag.view(), borrowed),
            (&zero, zero.view(), zero.view())
        );
        let sign = |value: Number| value.to_f64().is_sign_positive();
        let numbers = [tag.as_number(), borrowed.as_number(), read.as_number()];
        assert_eq!(numbers.map(|number| number.map(sign)), [Some(true); 3]);
    }
}
