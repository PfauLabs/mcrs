use mcrs_minecraft_nbt::WriteError;
use serde::Deserialize;
use std::collections::BTreeMap;

use serde::{Serialize, Serializer};

use crate::support::{
    ByteArray, Fault, IntArray, LongArray, file_bytes, fixture, hex, refusal, tag, tag_of_value,
    written,
};

#[track_caller]
fn assert_writes(value: impl Serialize, expected: &str) {
    assert_eq!(written(&value), Some(hex(expected)), "{expected}");
}

#[derive(Serialize)]
struct Field<T> {
    a: T,
}

#[derive(Serialize)]
struct Unit;

struct Blob(&'static [u8]);

impl Serialize for Blob {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_bytes(self.0)
    }
}

#[derive(Serialize)]
enum Kind {
    Plain,
    Newtype(i32),
    Tuple(i32, i32),
    Struct { x: i32 },
}

#[derive(Serialize)]
struct Name(&'static str);

#[test]
fn a_field_without_a_value_has_no_entry() {
    assert_writes(Field { a: None::<i32> }, "0a00");
    assert_writes(Field { a: () }, "0a00");
    assert_writes(Field { a: Unit }, "0a00");
    assert_writes(Field { a: Some(1) }, "0a 03 0001 61 00000001 00");
}

#[test]
fn each_type_has_one_tag_kind() {
    assert_writes(true, "01 01");
    assert_writes(-2i8, "01 fe");
    assert_writes(-2i16, "02 fffe");
    assert_writes(-2i32, "03 fffffffe");
    assert_writes(-2i64, "04 fffffffffffffffe");
    assert_writes(1.5f32, "05 3fc00000");
    assert_writes(1.5f64, "06 3ff8000000000000");
    assert_writes(-0.0f32, "05 00000000");
    assert_writes(-0.0f64, "06 0000000000000000");
    assert_writes(200u8, "01 c8");
    assert_writes(60_000u16, "02 ea60");
    assert_writes(u32::MAX, "03 ffffffff");
    assert_writes(u64::MAX, "04 ffffffffffffffff");
    assert_writes("hi", "08 0002 6869");
    assert_writes("a\0\u{1F600}", "08 0009 61 c080 eda0bd edb880");
    assert_writes(Blob(&[7, 8]), "07 00000002 0708");
    assert_writes(vec![1i32, 2], "09 03 00000002 00000001 00000002");
    assert_writes((1i16, 2i16), "09 02 00000002 0001 0002");
    assert_writes(Vec::<i32>::new(), "09 00 00000000");
    assert_writes(ByteArray(vec![-1]), "07 00000001 ff");
    assert_writes(IntArray(vec![-1]), "0b 00000001 ffffffff");
    assert_writes(LongArray(vec![-1]), "0c 00000001 ffffffffffffffff");
    assert_writes([1u8], "09 01 00000001 01");
    assert_writes(BTreeMap::from([("a", 1i8)]), "0a 01 0001 61 01 00");
    assert_writes(Field { a: 1i8 }, "0a 01 0001 61 01 00");
    assert_writes(Kind::Plain, "08 0005 506c61696e");
}

#[test]
fn a_value_without_a_tag_is_an_error() {
    assert!(refusal(&1i128).is_some());
    assert!(refusal(&1u128).is_some());
    assert_eq!(refusal(&Kind::Newtype(1)), Some(Fault::Unsupported));
    assert_eq!(refusal(&Kind::Tuple(1, 2)), Some(Fault::Unsupported));
    assert_eq!(refusal(&Kind::Struct { x: 1 }), Some(Fault::Unsupported));
    assert_writes(None::<i32>, "00");
    assert_writes((), "00");
    assert_writes(Unit, "00");
    assert!(refusal(&vec![Some(1), None]).is_some());
    assert!(refusal(&[()]).is_some());
    assert_eq!(written(&1i128), None);
    assert_eq!(written(&Kind::Newtype(1)), None);
    assert_eq!(written(&vec![Some(1), None]), None);
}

#[test]
fn a_key_is_text() {
    assert_writes(BTreeMap::from([(Some("a"), 1i8)]), "0a 01 0001 61 01 00");
    let key = BTreeMap::from([(1, 2)]);
    assert_eq!(refusal(&key), Some(Fault::KeyNotString));
    assert_eq!(written(&key), None);
}

struct Pairs(&'static [(&'static str, Option<i32>)]);

impl Serialize for Pairs {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_map(self.0.iter().copied())
    }
}

#[test]
fn a_repeated_map_key_keeps_its_first_place_and_its_last_value_in_the_tree() {
    let pairs = Pairs(&[
        ("a", Some(1)),
        ("b", Some(2)),
        ("c", None),
        ("a", Some(3)),
        ("b", None),
    ]);
    assert_eq!(
        tag_of_value(&pairs),
        tag("0a 03 0001 61 00000003 03 0001 62 00000002 00")
    );
}

#[test]
fn a_tag_is_written_as_the_bytes_it_was_read_from() {
    let cases = [
        "0a 08 0004 74657874 0001 61 09 0005 6578747261 0a 00000002 \
         08 0000 0001 62 00 08 0004 74657874 0001 63 01 0004 626f6c64 01 00 00",
        "09 0a 00000002 0a 0000 03 0000 00000001 00 00 03 0001 61 00000002 00",
        "09 0a 00000002 0a 0000 03 0000 00000001 00 00 0a 0000 08 0000 0001 78 00 00",
        "09 0a 00000002 08 0000 0009 64656570736c617465 00 08 0002 6964 0006 6c696368656e 00",
        "09 0a 00000002 09 0000 0a 00000003 03 0000 00000001 00 08 0000 0001 78 00 \
         01 0001 61 01 00 00 03 0000 00000003 00",
        "0a 09 0004 6c697374 00 00000000 0a 0008 636f6d706f756e64 00 00",
        "0a 02 0001 73 fffe 04 0001 6c 8000000000000000 07 0001 62 00000003 0001ff \
         0b 0001 69 00000002 00000001 fffffffe 0c 0001 71 00000001 7fffffffffffffff 00",
        "09 08 00000002 0004 61c08062 0006 eda0bdedb880",
        "09 07 00000002 00000002 0102 00000000",
        "09 0b 00000001 00000002 ffffffff 7fffffff",
        "09 0c 00000001 00000001 8000000000000000",
    ];
    for case in cases {
        let bytes = hex(case);
        assert_eq!(written(&tag(case)), Some(bytes), "{case}");
    }
}

#[test]
fn a_tuple_of_mixed_types_is_a_compound_list_with_wrappers() {
    #[derive(Serialize)]
    struct X {
        x: i8,
    }
    assert_writes(
        Field {
            a: ("a", X { x: 1 }, 5i32),
        },
        "0a 09 0001 61 0a 00000003 08 0000 0001 61 00 01 0001 78 01 00 03 0000 00000005 00 00",
    );
}

#[derive(Serialize)]
struct Pinned {
    flag: bool,
    int: u32,
    zero: f32,
    skipped: Option<i32>,
    map: BTreeMap<&'static str, Option<i32>>,
    mode: Name,
    uuid: IntArray,
    tuple: (i8, &'static str),
}

const PINNED: &str = "\
    01 0004 666c6167 01 \
    03 0003 696e74 ffffffff \
    05 0004 7a65726f 00000000 \
    0a 0003 6d6170 03 0004 6b657074 00000001 00 \
    08 0004 6d6f6465 0001 6d \
    0b 0004 75756964 00000002 00000001 fffffffe \
    09 0005 7475706c65 0a 00000002 01 0000 ff 00 08 0000 0001 79 00 \
    00";

#[test]
fn a_struct_is_written_as_the_pinned_bytes_in_both_forms() {
    let value = Pinned {
        flag: true,
        int: u32::MAX,
        zero: -0.0,
        skipped: None,
        map: BTreeMap::from([("kept", Some(1)), ("dropped", None)]),
        mode: Name("m"),
        uuid: IntArray(vec![1, -2]),
        tuple: (-1, "y"),
    };
    assert_writes(&value, &format!("0a {PINNED}"));
    assert_eq!(file_bytes(&value), Ok(hex(&format!("0a 0000 {PINNED}"))));
}

#[test]
fn the_root_of_a_file_is_a_compound() {
    assert_eq!(file_bytes(&-7i32), Err(Fault::RootKind));
    assert_eq!(file_bytes(&vec![1i32]), Err(Fault::RootKind));
    assert_eq!(file_bytes(&None::<i32>), Err(Fault::AbsentRoot));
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
    file: usize,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Length {
    Bytes(usize),
    Refused(String),
}

#[test]
fn a_string_over_65535_bytes_is_an_error() {
    let fixture: Long = fixture("nbt-binary.json");
    for case in &fixture.long_strings {
        let name = case.name.as_str();
        let value = case.text.repeat(case.repeat);
        let network = written(&Field { a: value.as_str() }).map(|bytes| bytes.len());
        let expected = match &case.network {
            Length::Bytes(length) => Some(*length),
            Length::Refused(result) => {
                assert_eq!(result, "refused", "{name}");
                None
            }
        };
        assert_eq!(network, expected, "{name}");
        let file = file_bytes(&Field { a: value.as_str() });
        if expected.is_some() {
            assert_eq!(file.map(|bytes| bytes.len()), Ok(case.file), "{name}");
        } else {
            assert_eq!(file, Err(Fault::TooLong), "{name}");
            assert_eq!(refusal(&Field { a: value.as_str() }), Some(Fault::TooLong));
            let key = BTreeMap::from([(value.as_str(), 1i8)]);
            assert_eq!(refusal(&key), Some(Fault::TooLong), "{name} as a key");
            assert_eq!(written(&key), None, "{name} as a key");
        }
    }
}

struct Hinted<T, const HINT: usize>(Vec<T>);

struct Hint<I>(I, usize);

impl<I: Iterator> Iterator for Hint<I> {
    type Item = I::Item;

    fn next(&mut self) -> Option<I::Item> {
        self.0.next()
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.1, Some(self.1))
    }
}

impl<T: Serialize, const HINT: usize> Serialize for Hinted<T, HINT> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(Hint(self.0.iter(), HINT))
    }
}

struct Longs<const HINT: usize>(Vec<i64>);

impl<const HINT: usize> Serialize for Longs<HINT> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        mcrs_minecraft_nbt_serde::nbt_long_array(Hinted::<_, HINT>(self.0.clone()), serializer)
    }
}

struct Alternating(std::cell::Cell<u8>);

impl Serialize for Alternating {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.0.set(self.0.get() + 1);
        if self.0.get() % 2 == 1 {
            serializer.serialize_i32(1)
        } else {
            serializer.serialize_str("a")
        }
    }
}

#[test]
fn a_length_that_an_iterator_reports_wrong_gives_the_right_bytes_or_an_error() {
    assert_writes(Hinted::<_, 1>(vec![1i8, 2, 3]), "09 01 00000003 010203");
    assert_writes(Hinted::<_, 9>(vec![1i8, 2]), "09 01 00000002 0102");
    let array = "0c 00000002 0000000000000001 0000000000000002";
    assert_writes(Longs::<2>(vec![1, 2]), array);
    assert_writes(Longs::<9>(vec![1, 2]), array);
    let mut bytes = vec![7];
    assert_eq!(
        mcrs_minecraft_nbt_serde::write_network(&Longs::<1>(vec![1, 2]), &mut bytes),
        Err(WriteError::Length.into())
    );
    assert_eq!(bytes, [7]);
}

#[test]
fn a_value_is_asked_for_its_content_one_time() {
    let value = Alternating(std::cell::Cell::default());
    let entry = Field { a: &value };
    let mut bytes = Vec::new();
    for (expected, calls) in [
        ("0a 03 0001 61 00000001 00", 1),
        ("0a 08 0001 61 0001 61 00", 2),
    ] {
        bytes.clear();
        mcrs_minecraft_nbt_serde::write_network(&entry, &mut bytes).unwrap();
        assert_eq!((&bytes, value.0.get()), (&hex(expected), calls));
    }
    bytes.clear();
    mcrs_minecraft_nbt_serde::write_network(&[&value, &value], &mut bytes).unwrap();
    assert_eq!(
        bytes,
        hex("09 0a 00000002 03 0000 00000001 00 08 0000 0001 61 00")
    );
}

#[test]
fn a_changed_list_keeps_each_element_at_each_size() {
    for before in [1, 2, 16, 17, 200] {
        for text in ["", "a", "a text of more than one block of the writer"] {
            let first = vec![text; before];
            let nested = ((&first[..], 1, Field { a: "b" }), &first[..], 2.5f64);
            let bytes = written(&Mixed(&first, &nested)).unwrap();
            assert_eq!(
                bytes[..6],
                hex("09 0a")[..]
                    .iter()
                    .copied()
                    .chain((before as u32 + 1).to_be_bytes())
                    .collect::<Vec<_>>()
            );
        }
    }
}

struct Mixed<'a, T>(&'a [&'a str], &'a T);

impl<T: Serialize> Serialize for Mixed<'_, T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeSeq;
        let mut list = serializer.serialize_seq(None)?;
        for text in self.0 {
            list.serialize_element(text)?;
        }
        list.serialize_element(self.1)?;
        list.end()
    }
}

#[test]
fn a_text_of_each_length_keeps_its_characters() {
    for length in 0..70 {
        for odd in ["", "\0", "\u{e9}", "\u{ffff}", "\u{1f600}", "\u{10ffff}"] {
            for at in [0, length / 2, length] {
                let text = format!("{}{odd}{}", "a".repeat(at), "b".repeat(length - at));
                let read: String = mcrs_minecraft_nbt_serde::from_network(
                    &mut &*written(&text).unwrap(),
                    &mut mcrs_minecraft_nbt::Budget::unlimited(),
                )
                .unwrap();
                assert_eq!(read, text);
            }
        }
    }
}

#[test]
fn a_write_continues_in_a_buffer_of_each_capacity() {
    let value = Field {
        a: (
            vec!["text"; 90],
            LongArray(vec![7; 300]),
            ByteArray(vec![7; 9000]),
            "c".repeat(5000),
        ),
    };
    let expected = written(&value).unwrap();
    for capacity in [0, 1, 64, 700, 5000, expected.len(), 2 * expected.len()] {
        let mut bytes = Vec::with_capacity(capacity);
        mcrs_minecraft_nbt_serde::write_network(&value, &mut bytes).unwrap();
        assert_eq!(bytes, expected, "{capacity}");
    }
}
