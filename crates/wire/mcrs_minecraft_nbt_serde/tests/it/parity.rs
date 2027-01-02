use std::any::type_name;
use std::collections::BTreeMap;
use std::fmt::Debug;
use std::io::Read;
use std::marker::PhantomData;

use flate2::read::GzDecoder;
use mcrs_minecraft_nbt::Budget;
use mcrs_minecraft_nbt_serde::{Error, from_network, from_network_seed};
use serde::Deserialize;
use serde::de::{DeserializeOwned, IgnoredAny};

use crate::support::{AnyCompound, AnyTag, IntArray};

const PLAYER: &[u8] = include_bytes!(
    "../../../../../tools/fixtures/mcrs_minecraft_registry_fixtures/tests/fixtures/vanilla_player.dat"
);

#[derive(Debug, PartialEq, Deserialize)]
struct Player {
    #[serde(rename = "DataVersion")]
    data_version: i32,
    #[serde(rename = "Pos")]
    position: Vec<f64>,
    #[serde(rename = "Rotation")]
    rotation: Vec<f32>,
    #[serde(rename = "UUID")]
    uuid: IntArray,
    #[serde(rename = "OnGround")]
    on_ground: bool,
    #[serde(rename = "Dimension")]
    dimension: String,
    #[serde(default)]
    attributes: Vec<Attribute>,
    abilities: BTreeMap<String, f32>,
    #[serde(rename = "recipeBook", default)]
    recipe_book: Option<AnyTag>,
}

#[derive(Debug, PartialEq, Deserialize)]
struct Attribute {
    id: String,
    base: f64,
}

fn network() -> Vec<u8> {
    let mut bytes = Vec::new();
    GzDecoder::new(PLAYER)
        .read_to_end(&mut bytes)
        .expect("the fixture is a gzip file");
    bytes.drain(1..3);
    bytes
}

fn cost<T: DeserializeOwned>(mut bytes: &[u8]) -> Budget {
    let whole = Budget::default();
    let mut left = whole;
    from_network::<T>(&mut bytes, &mut left).expect("the fixture is a player");
    Budget {
        bytes: whole.bytes - left.bytes,
        tags: whole.tags - left.tags,
    }
}

#[track_caller]
fn assert_agree<T: DeserializeOwned + Debug>(bytes: &[u8], limit: Budget, place: &str) -> bool {
    let (mut rest, mut budget) = (bytes, limit);
    let read = from_network::<T>(&mut rest, &mut budget);
    let (mut exact_rest, mut exact_budget) = (bytes, limit);
    let exact = from_network_seed(PhantomData::<T>, &mut exact_rest, &mut exact_budget);
    let shown = |read: &Result<T, Error>| match read {
        Ok(value) => format!("{value:?}"),
        Err(error) => error.to_string(),
    };
    assert_eq!(
        (shown(&read), rest.len(), budget),
        (shown(&exact), exact_rest.len(), exact_budget),
        "{} {place}",
        type_name::<T>()
    );
    read.is_ok()
}

fn compare_reads<T: DeserializeOwned + Debug>(changes: impl Iterator<Item = u8> + Clone) {
    let mut bytes = network();
    let cost = cost::<T>(&bytes);
    let short = |bytes, tags| Budget {
        bytes: cost.bytes - bytes,
        tags: cost.tags - tags,
    };
    assert!(assert_agree::<T>(&bytes, cost, "at its cost"));
    assert!(!assert_agree::<T>(&bytes, short(1, 0), "one byte short"));
    assert!(!assert_agree::<T>(&bytes, short(0, 1), "one tag short"));
    for length in 0..bytes.len() {
        let place = format!("cut at {length}");
        assert!(!assert_agree::<T>(&bytes[..length], cost, &place));
    }
    for at in 0..bytes.len() {
        for bits in changes.clone() {
            bytes[at] ^= bits;
            assert_agree::<T>(&bytes, cost, &format!("byte {at} with {bits:#x}"));
            bytes[at] ^= bits;
        }
    }
}

fn compare_each_type(changes: impl Iterator<Item = u8> + Clone) {
    compare_reads::<AnyCompound>(changes.clone());
    compare_reads::<Player>(changes.clone());
    compare_reads::<IgnoredAny>(changes);
}

#[test]
fn a_cut_or_changed_player_gives_one_result_in_both_readers() {
    compare_each_type([0x01, 0x80].into_iter());
}

mod exhaustive {
    use super::*;

    #[test]
    fn each_changed_byte_gives_one_result_in_both_readers() {
        compare_each_type(1..=u8::MAX);
    }
}
