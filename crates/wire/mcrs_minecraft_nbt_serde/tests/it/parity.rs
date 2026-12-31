use std::any::type_name;
use std::collections::BTreeMap;
use std::fmt::Debug;
use std::io::Read;

use flate2::read::GzDecoder;
use serde::Deserialize;
use serde::de::{DeserializeOwned, IgnoredAny};

use crate::support::{
    AnyCompound, AnyTag, Failure, IntArray, from_file, from_stream, from_walk, from_walked_file,
};

const PLAYER: &[u8] = include_bytes!(
    "../../../../data/registry/mcrs_minecraft_registry_fixtures/tests/fixtures/vanilla_player.dat"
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

type Differences = BTreeMap<String, (usize, String)>;
type Reader<T> = fn(&[u8]) -> Result<T, Failure>;

fn file() -> Vec<u8> {
    let mut bytes = Vec::new();
    GzDecoder::new(PLAYER)
        .read_to_end(&mut bytes)
        .expect("the fixture is a gzip file");
    bytes
}

fn network() -> Vec<u8> {
    let mut bytes = file();
    bytes.drain(1..3);
    bytes
}

fn compare_reads<T: PartialEq + Debug>(
    differences: &mut Differences,
    bytes: &[u8],
    changes: impl Iterator<Item = u8> + Clone,
    walk: Reader<T>,
    present: Reader<T>,
) {
    if let Err(failure) = walk(bytes) {
        panic!("{failure:?}");
    }
    let mut compare = |place: String, changed: &[u8], whole: bool| {
        let (walked, present) = (walk(changed), present(changed));
        let same = match (&walked, &present) {
            (Err(_), Err(_)) if !whole => true,
            _ => walked == present || format!("{walked:?}") == format!("{present:?}"),
        };
        if !same {
            let (count, _) = differences
                .entry(format!(
                    "walk {:?}, present {:?}",
                    walked.err(),
                    present.err()
                ))
                .or_insert((0, place));
            *count += 1;
        }
    };
    for length in 0..bytes.len() {
        compare(
            format!("{} cut at {length}", type_name::<T>()),
            &bytes[..length],
            true,
        );
    }
    let mut changed = bytes.to_vec();
    for at in 0..bytes.len() {
        for bits in changes.clone() {
            changed[at] ^= bits;
            compare(
                format!("{} byte {at} with {bits:#x}", type_name::<T>()),
                &changed,
                false,
            );
            changed[at] ^= bits;
        }
    }
}

fn compare_both_forms<T>(differences: &mut Differences, changes: impl Iterator<Item = u8> + Clone)
where
    T: DeserializeOwned + PartialEq + Debug,
{
    compare_reads::<T>(
        differences,
        &file(),
        changes.clone(),
        from_walked_file,
        from_file,
    );
    compare_reads::<T>(differences, &network(), changes, from_walk, from_stream);
}

fn assert_each_type_reads_the_same(changes: impl Iterator<Item = u8> + Clone) {
    let mut differences = BTreeMap::new();
    compare_both_forms::<AnyCompound>(&mut differences, changes.clone());
    compare_both_forms::<Player>(&mut differences, changes.clone());
    compare_both_forms::<IgnoredAny>(&mut differences, changes);
    assert!(differences.is_empty(), "{differences:#?}");
}

#[test]
fn a_cut_file_gives_the_same_error_and_a_changed_file_the_same_value() {
    assert_each_type_reads_the_same([0x01, 0x80].into_iter());
}

mod exhaustive {
    use super::*;

    #[test]
    fn each_change_of_a_file_gives_the_same_value() {
        assert_each_type_reads_the_same(1..=u8::MAX);
    }
}
