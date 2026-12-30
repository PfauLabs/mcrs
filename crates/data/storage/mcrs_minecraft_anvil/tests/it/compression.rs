use crate::fixture::{
    Fixture, GZIP, LZ4, NONE, STONE, TestRegistry, ZLIB, block, chunk_nbt, chunk_parser, container,
    read_one, read_region_record, section,
};
use mcrs_minecraft_chunk::PalettedContainer::Homogeneous;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_region_file::{RegionErrorKind, RegionFile};
use mcrs_voxel::ColumnPos;

#[test]
fn every_compression_id_round_trips() {
    let fixture = Fixture::new("compression");
    let root = chunk_nbt(
        0,
        0,
        vec![NbtTag::Compound(section(
            0,
            container(vec![NbtTag::Compound(block("minecraft:stone"))], None),
        ))],
    );
    for version in [GZIP, ZLIB, NONE, LZ4] {
        let chunk = read_one(&fixture, version, &root).unwrap();
        assert_eq!(chunk.sections.len(), 1, "compression {version}");
        assert_eq!(
            chunk.sections[0].block_states,
            Some(Homogeneous(STONE)),
            "compression {version}"
        );
    }
}

#[test]
fn custom_compression_is_a_loud_error() {
    let fixture = Fixture::new("custom");
    let path = fixture.region(0, 0, &[(0, 0, 127, b"whatever".to_vec())]);
    let err = read_region_record(
        &RegionFile::open(&path).unwrap(),
        ColumnPos::new(0, 0),
        chunk_parser(ColumnPos::new(0, 0), &TestRegistry::default()),
    )
    .unwrap_err();
    assert!(
        matches!(err.kind, RegionErrorKind::CustomCompression { .. }),
        "{err}"
    );
    assert!(err.to_string().contains("127"), "{err}");
}
