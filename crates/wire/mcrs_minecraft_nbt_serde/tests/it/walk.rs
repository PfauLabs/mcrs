use std::collections::BTreeMap;

use mcrs_minecraft_nbt::{Budget, ReadError};
use mcrs_minecraft_nbt_serde::{Refusal, WalkError, walk_from, walk_from_seed};
use serde::de::{DeserializeOwned, IgnoredAny};
use serde::{Deserialize, Deserializer};

use crate::support::hex;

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

fn read<T: DeserializeOwned>(bytes: &[u8]) -> Result<T, WalkError> {
    walk_from(&mut &*bytes, &mut Budget::unlimited())
}

const fn refused(error: ReadError) -> WalkError {
    WalkError::Refused(Refusal::Read(error))
}

#[test]
fn the_last_repeated_key_wins() {
    let twice = hex("0a 03 0001 61 00000001 03 0001 62 00000002 03 0001 61 00000003 00");
    let expected = Pair { a: 3, b: 2 };
    assert_eq!(read(&twice), Ok(expected));
    let seeded = walk_from_seed(
        std::marker::PhantomData::<Pair>,
        &mut &twice[..],
        &mut Budget::unlimited(),
    );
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
    let read: Result<Pair, _> = walk_from(&mut &bytes[..], &mut walked);
    assert_eq!(read, Ok(Pair { a: 1, b: 0 }));
    assert_eq!(walked, checked);
    let spent = Budget::default().tags - checked.tags;
    let mut small = Budget {
        tags: spent - 1,
        ..Budget::default()
    };
    let read: Result<Pair, _> = walk_from(&mut &bytes[..], &mut small);
    assert_eq!(read, Err(refused(ReadError::Budget)));
}
