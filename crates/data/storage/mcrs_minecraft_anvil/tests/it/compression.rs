use crate::fixture::{
    Fixture, GZIP, LZ4, NONE, STONE, TestRegistry, ZLIB, block, chunk_nbt, container, read_one,
    section,
};
use mcrs_minecraft_anvil::{RegionErrorKind, RegionFile};
use mcrs_minecraft_chunk::PalettedContainer::Homogeneous;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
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
    let err = RegionFile::open(&path)
        .unwrap()
        .read_chunk(
            ColumnPos::new(0, 0),
            &TestRegistry::default(),
            &TestRegistry::default(),
        )
        .unwrap_err();
    assert!(
        matches!(err.kind, RegionErrorKind::CustomCompression { .. }),
        "{err}"
    );
    assert!(err.to_string().contains("127"), "{err}");
}
