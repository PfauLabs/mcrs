use std::collections::BTreeMap;

use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_nbt_serde::encode_wire_bytes;
use mcrs_minecraft_nbt_serde::nbt_int_array;
use mcrs_minecraft_nbt_serde::to_nbt_tag;
use mcrs_minecraft_wire::Encode;
use serde::Serialize;
use serde::Serializer;

#[derive(Serialize)]
enum Mode {
    Survival,
}

struct Bytes(&'static [u8]);

impl Serialize for Bytes {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_bytes(self.0)
    }
}

struct Uuid([i32; 4]);

impl Serialize for Uuid {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        nbt_int_array(self.0, serializer)
    }
}

#[derive(Serialize)]
struct Typed {
    flag: bool,
    small: u8,
    medium: u16,
    int: u32,
    long: u64,
    zero: f32,
    double_zero: f64,
    skipped: Option<i32>,
    map: BTreeMap<&'static str, Option<i32>>,
    bytes: Bytes,
    mode: Mode,
    uuid: Uuid,
    tuple: (i8, &'static str),
}

#[derive(Serialize)]
#[serde(untagged)]
enum Row {
    Tag(NbtTag),
    Typed(Typed),
    Optional(Option<i32>),
    Optionals(Vec<Option<i32>>),
    Char(char),
    IntKeys(BTreeMap<i32, i32>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Outcome {
    Written,
    Refused,
}

struct Case {
    label: &'static str,
    row: Row,
    outcome: Outcome,
}

fn case(label: &'static str, row: Row) -> Case {
    Case {
        label,
        row,
        outcome: Outcome::Written,
    }
}

fn refused(label: &'static str, row: Row) -> Case {
    Case {
        label,
        row,
        outcome: Outcome::Refused,
    }
}

fn compound(entries: impl IntoIterator<Item = (&'static str, NbtTag)>) -> NbtTag {
    NbtTag::Compound(NbtCompound {
        child_tags: entries
            .into_iter()
            .map(|(key, value)| (key.to_owned(), value))
            .collect(),
    })
}

fn text(value: &str) -> NbtTag {
    NbtTag::String(value.to_owned())
}

fn cases() -> Vec<Case> {
    let styled = compound([("text", text("c")), ("bold", NbtTag::Byte(1))]);
    vec![
        case(
            "a mixed list of a string and a compound",
            Row::Tag(compound([
                ("text", text("a")),
                ("extra", NbtTag::List(vec![text("b"), styled.clone()])),
            ])),
        ),
        case(
            "a list of compounds with a wrapper",
            Row::Tag(NbtTag::List(vec![
                compound([("", NbtTag::Int(1))]),
                compound([("a", NbtTag::Int(2))]),
            ])),
        ),
        case(
            "a list of wrappers only",
            Row::Tag(NbtTag::List(vec![
                compound([("", NbtTag::Int(1))]),
                compound([("", text("x"))]),
            ])),
        ),
        case(
            "a nested mixed list",
            Row::Tag(NbtTag::List(vec![
                NbtTag::List(vec![NbtTag::Int(1), text("x"), styled]),
                NbtTag::Int(3),
            ])),
        ),
        case(
            "an empty list and an empty compound",
            Row::Tag(compound([
                ("list", NbtTag::List(Vec::new())),
                ("compound", compound([])),
            ])),
        ),
        case(
            "each number and array kind",
            Row::Tag(compound([
                ("short", NbtTag::Short(-2)),
                ("long", NbtTag::Long(i64::MIN)),
                ("float", NbtTag::Float(-0.0)),
                ("double", NbtTag::Double(1.5)),
                ("bytes", NbtTag::ByteArray(Box::new([0, 1, 255]))),
                ("ints", NbtTag::IntArray(vec![1, -2, 3, -4])),
                ("longs", NbtTag::LongArray(vec![i64::MAX])),
            ])),
        ),
        case(
            "strings with a NUL and a character outside the BMP",
            Row::Tag(NbtTag::List(vec![text("a\0b"), text("\u{1F600}")])),
        ),
        refused(
            "a string over 65535 bytes",
            Row::Tag(text(&"x".repeat(70_000))),
        ),
        case(
            "a typed value",
            Row::Typed(Typed {
                flag: true,
                small: 200,
                medium: 60_000,
                int: u32::MAX,
                long: u64::MAX,
                zero: -0.0,
                double_zero: -0.0,
                skipped: None,
                map: BTreeMap::from([("kept", Some(1)), ("dropped", None)]),
                bytes: Bytes(&[7, 8]),
                mode: Mode::Survival,
                uuid: Uuid([1, -2, 3, -4]),
                tuple: (-1, "y"),
            }),
        ),
        refused("a root None", Row::Optional(None)),
        refused("a None in a list", Row::Optionals(vec![Some(1), None])),
        refused("a char", Row::Char('c')),
        refused(
            "a map with int keys",
            Row::IntKeys(BTreeMap::from([(1, 2)])),
        ),
    ]
}

#[test]
fn the_byte_writer_writes_the_bytes_of_the_tag_tree_writer() {
    for Case {
        label,
        row,
        outcome,
    } in cases()
    {
        let mut tree = Vec::new();
        let tree_outcome = match to_nbt_tag(&row) {
            Ok(NbtTag::End) | Err(_) => Outcome::Refused,
            Ok(tag) => match tag.encode(&mut tree) {
                Ok(()) => Outcome::Written,
                Err(_) => Outcome::Refused,
            },
        };
        let mut bytes = vec![0xAA];
        let bytes_outcome = match encode_wire_bytes(&row, &mut bytes) {
            Ok(()) => Outcome::Written,
            Err(_) => Outcome::Refused,
        };
        assert_eq!([tree_outcome, bytes_outcome], [outcome; 2], "{label}");
        let expected: &[u8] = match outcome {
            Outcome::Written => &tree,
            Outcome::Refused => &[],
        };
        assert_eq!(bytes[1..], *expected, "{label}");
        assert_eq!(bytes[0], 0xAA, "{label}");
    }
}
