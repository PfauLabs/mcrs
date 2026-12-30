use crate::fixture::{
    DEEPSLATE, EXTERNAL, Fixture, GZIP, LZ4, NONE, TestRegistry, ZLIB, block, chunk_nbt,
    chunk_parser, compress, container, nbt_bytes, read_region_record, section,
};
use mcrs_minecraft_chunk::PalettedContainer::Homogeneous;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_region_file::{MethodRecovery, RecordMethod, RegionErrorKind, RegionFile};
use mcrs_voxel::ColumnPos;

#[test]
fn external_chunks_come_from_the_mcc_file() {
    let fixture = Fixture::new("external");
    let root = chunk_nbt(
        33,
        2,
        vec![NbtTag::Compound(section(
            1,
            container(vec![NbtTag::Compound(block("minecraft:deepslate"))], None),
        ))],
    );
    fixture.external(33, 2, &compress(ZLIB, &nbt_bytes(&root)));
    let path = fixture.region(1, 0, &[(33, 2, ZLIB | EXTERNAL, Vec::new())]);

    let region = RegionFile::open(&path).unwrap();
    assert_eq!(
        region.present().collect::<Vec<_>>(),
        vec![ColumnPos::new(33, 2)]
    );
    let chunk = read_region_record(
        &region,
        ColumnPos::new(33, 2),
        chunk_parser(ColumnPos::new(33, 2), &TestRegistry::default()),
    )
    .unwrap()
    .unwrap()
    .value;
    assert_eq!(chunk.pos.x, 33);
    assert_eq!(chunk.sections[0].block_states, Some(Homogeneous(DEEPSLATE)));
}

#[test]
fn a_missing_mcc_file_is_a_loud_error() {
    let fixture = Fixture::new("external_missing");
    let path = fixture.region(0, 0, &[(0, 0, ZLIB | EXTERNAL, Vec::new())]);
    let err = read_region_record(
        &RegionFile::open(&path).unwrap(),
        ColumnPos::new(0, 0),
        chunk_parser(ColumnPos::new(0, 0), &TestRegistry::default()),
    )
    .unwrap_err();
    assert!(
        matches!(err.kind, RegionErrorKind::MissingExternal { .. }),
        "{err}"
    );
    assert!(err.to_string().contains("c.0.0.mcc"), "{err}");
}

#[test]
fn an_external_record_whose_file_has_another_method_reads_with_the_method_of_its_bytes() {
    enum Expect {
        Recovered(u8),
        Unreadable,
    }
    use Expect::*;
    let fixture = Fixture::new("external_method");
    let nbt = nbt_bytes(&chunk_nbt(0, 0, Vec::new()));
    let cases = [
        (ZLIB | EXTERNAL, LZ4, Recovered(LZ4)),
        (NONE | EXTERNAL, LZ4, Recovered(LZ4)),
        (LZ4 | EXTERNAL, ZLIB, Recovered(ZLIB)),
        (NONE | EXTERNAL, GZIP, Recovered(GZIP)),
        (ZLIB | EXTERNAL, NONE, Unreadable),
        (ZLIB, LZ4, Unreadable),
        (127 | EXTERNAL, LZ4, Unreadable),
        (5 | EXTERNAL, LZ4, Unreadable),
    ];
    for (stub, method, expect) in cases {
        let payload = compress(method, &nbt);
        let record = if stub & EXTERNAL == 0 {
            payload
        } else {
            fixture.external(0, 0, &payload);
            Vec::new()
        };
        let path = fixture.region(0, 0, &[(0, 0, stub, record)]);
        let read = read_region_record(
            &RegionFile::open(&path).unwrap(),
            ColumnPos::new(0, 0),
            chunk_parser(ColumnPos::new(0, 0), &TestRegistry::default()),
        );
        let case = format!("stub {stub}, file {method}");
        match (read, expect) {
            (Ok(Some(read)), Recovered(selected)) => assert_eq!(
                read.recovery,
                Some(MethodRecovery {
                    stub: RecordMethod::from_id(stub & !EXTERNAL).unwrap(),
                    selected: RecordMethod::from_id(selected).unwrap(),
                }),
                "{case}"
            ),
            (Err(_), Unreadable) => {}
            (read, _) => panic!("{case}: {read:?}"),
        }
    }
}
