use crate::fixture::{Fixture, ZLIB, chunk_with_retrogen, read_one, retrogen_record};
use mcrs_minecraft_anvil::ChunkError;
use mcrs_minecraft_chunk_key::chunk_status_keys::ChunkStatus;
use mcrs_minecraft_nbt::Compound;
use mcrs_minecraft_nbt::Tag;
use mcrs_minecraft_region_file::RegionErrorKind;

fn retrogen_error(name: &str, record: Compound) -> String {
    let fixture = Fixture::new(name);
    let err = read_one(
        &fixture,
        ZLIB,
        &chunk_with_retrogen("minecraft:terrain", record),
    )
    .unwrap_err();
    assert!(
        matches!(err.kind, RegionErrorKind::Parse(ChunkError::Nbt(_))),
        "{err}"
    );
    err.to_string()
}

#[test]
fn an_unregistered_status_in_retrogen_is_a_load_error() {
    retrogen_error(
        "retrogen_unregistered_target",
        retrogen_record("minecraft:not_a_status", &[]),
    );
    retrogen_error(
        "retrogen_unregistered_rerun",
        retrogen_record("minecraft:full", &["minecraft:not_a_status"]),
    );
}

#[test]
fn a_malformed_missing_bedrock_reads_as_absent() {
    let fixture = Fixture::new("malformed_bedrock");
    let malformed = [
        Tag::from("not a bit set".to_string()),
        Tag::Int(7),
        Tag::Compound(Compound::new()),
        Tag::from(vec![Tag::from("x".to_string())]),
        Tag::from(vec![Tag::Long(1), Tag::from("x".to_string())]),
    ];
    for value in malformed {
        let mut record = retrogen_record("minecraft:full", &["minecraft:biomes"]);
        record.insert("has_below_zero_retrogen", true);
        record.insert("missing_bedrock", value.clone());
        let chunk = read_one(
            &fixture,
            ZLIB,
            &chunk_with_retrogen("minecraft:terrain", record),
        )
        .unwrap_or_else(|err| panic!("{value:?}: {err}"));
        let retrogen = chunk.retrogen.unwrap();
        assert!(retrogen.missing_bedrock.is_empty(), "{value:?}");
        assert!(retrogen.has_below_zero_retrogen, "{value:?}");
        assert_eq!(retrogen.statuses_to_rerun, vec![ChunkStatus::Biomes]);
    }
}

#[test]
fn missing_bedrock_reads_an_array_or_a_list_of_numbers_element_by_element() {
    let fixture = Fixture::new("bedrock_by_element");
    let stored = [
        (Tag::from(vec![1, 2]), vec![1, 2]),
        (Tag::from(vec![1, 2, 3]), vec![1, 2, 3]),
        (Tag::from(vec![-1, 4]), vec![-1, 4]),
        (Tag::ByteArray(Box::new([1; 8])), vec![1; 8]),
        (Tag::ByteArray(Box::new([0xff, 2])), vec![-1, 2]),
        (Tag::from(vec![i64::MIN, 9]), vec![i64::MIN, 9]),
        (Tag::from(vec![Tag::Int(1), Tag::Int(2)]), vec![1, 2]),
        (Tag::from(vec![Tag::Long(6), Tag::Short(-7)]), vec![6, -7]),
        (Tag::from(vec![Tag::Double(5.0)]), vec![5]),
        (
            Tag::from(vec![Tag::Double(-2.7), Tag::Float(3.9)]),
            vec![-2, 3],
        ),
    ];
    for (value, words) in stored {
        let mut record = retrogen_record("minecraft:full", &["minecraft:biomes"]);
        record.insert("missing_bedrock", value.clone());
        let chunk = read_one(
            &fixture,
            ZLIB,
            &chunk_with_retrogen("minecraft:terrain", record),
        )
        .unwrap_or_else(|err| panic!("{value:?}: {err}"));
        assert_eq!(chunk.retrogen.unwrap().missing_bedrock, words, "{value:?}");
    }
}
