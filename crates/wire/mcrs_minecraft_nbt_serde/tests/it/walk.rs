use std::collections::BTreeMap;
use std::fmt::{self, Debug};

use mcrs_minecraft_nbt::{Budget, ReadError};
use mcrs_minecraft_nbt_serde::{Error, from_network, from_network_seed};
use serde::de::{DeserializeOwned, IgnoredAny, Visitor};
use serde::{Deserialize, Deserializer};

use crate::support::{AnyCompound, AnyTag, IntArray, from_stream, from_walk, hex};

#[derive(Debug, PartialEq, Deserialize)]
struct Pair {
    a: i32,
    #[serde(default)]
    b: i32,
}

#[derive(Debug, PartialEq, Deserialize)]
struct Outer {
    #[serde(deserialize_with = "swallowed")]
    p: Option<Pair>,
    #[serde(default)]
    q: i32,
}

fn swallowed<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<Pair>, D::Error> {
    Ok(Pair::deserialize(deserializer).ok())
}

fn read<T: DeserializeOwned>(bytes: &[u8]) -> Result<T, String> {
    message(from_network(&mut &*bytes, &mut Budget::unlimited()))
}

fn refused(error: ReadError) -> String {
    match error {
        ReadError::UnexpectedEnd => "NBT reading was cut short: failed to fill whole buffer".into(),
        ReadError::TooDeep => mcrs_minecraft_nbt::Error::TooDeep.to_string(),
        ReadError::Budget => mcrs_minecraft_nbt::Error::QuotaExceeded.to_string(),
        _ => error.to_string(),
    }
}

fn message<T>(read: Result<T, Error>) -> Result<T, String> {
    read.map_err(|error| error.to_string())
}

#[test]
fn the_last_repeated_key_wins() {
    let twice = hex("0a 03 0001 61 00000001 03 0001 62 00000002 03 0001 61 00000003 00");
    let expected = Pair { a: 3, b: 2 };
    assert_eq!(read(&twice), Ok(expected));
    let seeded = message(from_network_seed(
        std::marker::PhantomData::<Pair>,
        &mut &twice[..],
        &mut Budget::unlimited(),
    ));
    assert_eq!(seeded, Ok(Pair { a: 3, b: 2 }));
    assert_eq!(
        read(&twice),
        Ok(BTreeMap::from([("a".to_owned(), 3), ("b".to_owned(), 2)]))
    );
}

#[test]
fn a_replaced_value_of_another_kind_is_skipped() {
    let bytes = hex("0a 08 0001 61 0001 78 03 0001 61 00000003 00");
    assert_eq!(read(&bytes), Ok(Pair { a: 3, b: 0 }));
}

#[test]
fn a_swallowed_duplicate_still_gives_the_last_value() {
    let bytes =
        hex("0a 0a 0001 70 03 0001 61 00000001 03 0001 61 00000002 00 03 0001 71 00000007 00");
    assert_eq!(
        read(&bytes),
        Ok(Outer {
            p: Some(Pair { a: 2, b: 0 }),
            q: 7,
        })
    );
}

#[test]
fn a_swallowed_refusal_stands_after_the_value() {
    let bytes = hex("0a 0a 0001 70 08 0001 61 0001 78 00 03 0001 71 00000007 00");
    assert_eq!(read(&bytes), Ok(Outer { p: None, q: 7 }));
}

#[test]
fn each_truncation_is_refused() {
    let bytes = hex(
        "0a 03 0001 61 00000001 09 0001 6c 0a 00000001 08 0001 73 0001 78 00 \
         07 0001 63 00000002 0102 00",
    );
    assert_eq!(read(&bytes), Ok(Pair { a: 1, b: 0 }));
    for length in 0..bytes.len() {
        assert_eq!(
            read::<Pair>(&bytes[..length]),
            Err(refused(ReadError::UnexpectedEnd)),
            "{length}"
        );
    }
}

#[test]
fn depth_stops_at_512() {
    let nest = |levels: usize| {
        let mut bytes = vec![9];
        for _ in 1..levels {
            bytes.extend([9, 0, 0, 0, 1]);
        }
        bytes.extend([1, 0, 0, 0, 0]);
        bytes
    };
    assert_eq!(read::<IgnoredAny>(&nest(512)), Ok(IgnoredAny));
    assert_eq!(
        read::<IgnoredAny>(&nest(513)),
        Err(refused(ReadError::TooDeep))
    );
    let tree: Result<mcrs_minecraft_nbt::nbt_tag::NbtTag, _> = read(&nest(513));
    assert_eq!(tree, Err(refused(ReadError::TooDeep)));
}

#[test]
fn the_budget_is_the_budget_of_the_check() {
    let bytes = hex(
        "0a 03 0001 61 00000001 09 0001 6c 0a 00000002 08 0001 73 0001 78 00 00 \
         09 0001 69 03 00000002 00000001 00000002 0c 0001 63 00000001 0000000000000001 00",
    );
    let mut checked = Budget::default();
    let mut rest = &bytes[..];
    mcrs_minecraft_nbt::NetworkTag::read(&mut rest, &mut checked).expect("a tag");
    let mut walked = Budget::default();
    let read: Result<Pair, _> = message(from_network(&mut &bytes[..], &mut walked));
    assert_eq!(read, Ok(Pair { a: 1, b: 0 }));
    assert_eq!(walked, checked);
    let spent = Budget::default().tags - checked.tags;
    let mut small = Budget {
        tags: spent - 1,
        ..Budget::default()
    };
    let read: Result<Pair, _> = message(from_network(&mut &bytes[..], &mut small));
    assert_eq!(read, Err(refused(ReadError::Budget)));
}

#[track_caller]
fn assert_as_the_present_reader<T: DeserializeOwned + PartialEq + Debug>(text: &str) {
    let bytes = hex(text);
    let present = from_stream::<T>(&bytes).map_err(|failure| failure.fault);
    let walked = from_walk::<T>(&bytes).map_err(|failure| failure.fault);
    assert_eq!(walked, present, "{text}");
}

#[derive(Debug, PartialEq, Deserialize)]
struct Named {
    #[serde(rename = "\0", default)]
    nul: i32,
    #[serde(rename = "\u{1f600}", default)]
    astral: i32,
    #[serde(default)]
    a: i32,
}

#[test]
fn a_key_that_is_not_ascii_matches_its_field() {
    let bytes = hex("0a 03 0002 c080 00000001 03 0006 eda0bdedb880 00000002 00");
    let expected = Named {
        nul: 1,
        astral: 2,
        a: 0,
    };
    assert_eq!(from_walk::<Named>(&bytes), Ok(expected));
}

#[test]
fn a_malformed_key_gives_the_result_of_the_present_reader() {
    for bytes in [
        "0a 01 0001 ff 01 03 0001 61 00000005 00",
        "0a 0a 0001 7a 01 0001 ff 01 00 00",
        "0a 08 0001 7a 0001 ff 00",
        "0a 09 0001 7a 0a 00000001 01 0001 ff 01 00 00",
    ] {
        assert_as_the_present_reader::<Named>(bytes);
        assert_as_the_present_reader::<BTreeMap<String, IgnoredAny>>(bytes);
        assert_as_the_present_reader::<IgnoredAny>(bytes);
    }
}

#[derive(Debug, PartialEq, Deserialize)]
#[serde(untagged)]
enum Loose {
    Text(String),
    Bytes(Vec<i8>),
    Ints(Vec<i32>),
    Longs(Vec<i64>),
}

#[derive(Debug, PartialEq, Deserialize)]
struct Holder {
    a: Loose,
}

#[derive(Debug, PartialEq, Deserialize)]
struct Flat {
    #[serde(flatten)]
    rest: BTreeMap<String, Loose>,
}

#[derive(Debug, PartialEq, Deserialize)]
#[serde(tag = "t")]
enum Kinded {
    One { a: Loose },
}

#[derive(Debug, PartialEq, Deserialize)]
struct Typed {
    #[serde(default)]
    a: Option<IntArray>,
}

#[test]
fn an_array_reads_as_the_present_reader_reads_it() {
    for array in [
        "07 0001 61 00000002 01ff",
        "0b 0001 61 00000002 00000001 ffffffff",
        "0c 0001 61 00000001 ffffffffffffffff",
        "09 0001 61 03 00000001 00000007",
    ] {
        let bytes = format!("0a {array} 00");
        assert_as_the_present_reader::<AnyTag>(&bytes);
        assert_as_the_present_reader::<AnyCompound>(&bytes);
        assert_as_the_present_reader::<Holder>(&bytes);
        assert_as_the_present_reader::<Flat>(&bytes);
        assert_as_the_present_reader::<Typed>(&bytes);
        assert_as_the_present_reader::<Kinded>(&format!("0a 08 0001 74 0003 4f6e65 {array} 00"));
    }
}

#[derive(Debug, PartialEq, Deserialize)]
struct Turned {
    r: (i32, i32),
    a: i32,
}

#[test]
fn a_tuple_skips_the_rest_of_a_longer_list() {
    for list in [
        "09 0001 72 03 00000003 00000001 00000002 00000003",
        "09 0001 72 0a 00000003 03 0000 00000001 00 03 0000 00000002 00 00",
    ] {
        let bytes = hex(&format!("0a {list} 03 0001 61 00000007 00"));
        assert_eq!(read(&bytes), Ok(Turned { r: (1, 2), a: 7 }));
    }
}

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Readable(bool);

impl<'de> Deserialize<'de> for Readable {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let readable = deserializer.is_human_readable();
        IgnoredAny::deserialize(deserializer)?;
        Ok(Self(readable))
    }
}

#[derive(Debug, PartialEq, Deserialize)]
struct Forms {
    a: Readable,
    l: Vec<Readable>,
    i: Vec<Readable>,
    m: BTreeMap<Readable, Readable>,
}

#[derive(Debug, PartialEq)]
struct Name(String);

struct OnlyStr;

impl Visitor<'_> for OnlyStr {
    type Value = Name;

    fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        formatter.write_str("a key")
    }

    fn visit_str<E>(self, name: &str) -> Result<Name, E> {
        Ok(Name(name.to_owned()))
    }
}

macro_rules! key {
    ($name:ident, $method:ident) => {
        #[derive(Debug, PartialEq)]
        struct $name(Name);

        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                deserializer.$method(OnlyStr).map(Self)
            }
        }

        impl PartialOrd for $name {
            fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
                Some(self.cmp(other))
            }
        }

        impl Ord for $name {
            fn cmp(&self, other: &Self) -> std::cmp::Ordering {
                self.0.0.cmp(&other.0.0)
            }
        }

        impl Eq for $name {}
    };
}

key!(Identifier, deserialize_identifier);
key!(Any, deserialize_any);
key!(Str, deserialize_str);

#[derive(Debug, PartialEq, Deserialize)]
#[serde(tag = "t")]
enum Free {
    One { a: AnyTag },
}

#[test]
fn a_type_sees_the_forms_that_the_present_reader_gives_it() {
    let forms = "0a 01 0001 61 01 09 0001 6c 08 00000001 0001 78 \
                 07 0001 69 00000001 05 0a 0001 6d 01 0001 6b 01 00 00";
    assert_as_the_present_reader::<Forms>(forms);
    assert_eq!(
        read(&hex(forms)),
        Ok(Forms {
            a: Readable(false),
            l: vec![Readable(false)],
            i: vec![Readable(false)],
            m: BTreeMap::from([(Readable(true), Readable(false))]),
        })
    );

    for key in ["0001 61", "0002 c3a9", "0002 c080"] {
        let bytes = format!("0a 01 {key} 01 00");
        assert_as_the_present_reader::<BTreeMap<Identifier, i8>>(&bytes);
        assert_as_the_present_reader::<BTreeMap<Any, i8>>(&bytes);
        assert_as_the_present_reader::<BTreeMap<Str, i8>>(&bytes);
        assert!(
            read::<BTreeMap<Identifier, i8>>(&hex(&bytes)).is_ok(),
            "{key}"
        );
        assert!(read::<BTreeMap<Any, i8>>(&hex(&bytes)).is_ok(), "{key}");
        assert!(read::<BTreeMap<Str, i8>>(&hex(&bytes)).is_ok(), "{key}");
    }

    for value in [
        "01 0001 61 fd",
        "02 0001 61 012c",
        "05 0001 61 3fc00000",
        "07 0001 61 00000002 01c8",
        "0b 0001 61 00000001 00000007",
        "0c 0001 61 00000001 0000000000000007",
        "0a 0001 61 01 0001 62 01 0c 0001 63 00000000 00",
    ] {
        assert_as_the_present_reader::<Free>(&format!("0a 08 0001 74 0003 4f6e65 {value} 00"));
    }
}
