use std::path::Path;

use crate::fixture::{
    Fixture, NONE, TestRegistry, ZLIB, chunk_nbt, chunk_parser, read_one, single_slot,
};
use mcrs_minecraft_anvil::ChunkError;
use mcrs_minecraft_chunk::SectionKind;
use mcrs_minecraft_chunk::section::{Biomes, Blocks, NoiseBiomes};
use mcrs_minecraft_region_file::{RegionErrorKind, RegionFile};
use mcrs_voxel::ColumnPos;

#[test]
fn an_empty_slot_reads_as_absent() {
    let fixture = Fixture::new("absent");
    let path = fixture.region(0, 0, &single_slot(ZLIB, &chunk_nbt(0, 0, Vec::new())));
    let region = RegionFile::open(&path).unwrap();
    assert_eq!(region.present().count(), 1);
    assert!(
        region
            .read_record(
                ColumnPos::new(1, 0),
                chunk_parser(ColumnPos::new(1, 0), &TestRegistry::default())
            )
            .unwrap()
            .is_none()
    );
}

#[test]
fn a_chunk_outside_the_region_is_a_loud_error() {
    let fixture = Fixture::new("wrong_region");
    let path = fixture.region(0, 0, &single_slot(ZLIB, &chunk_nbt(0, 0, Vec::new())));
    let err = RegionFile::open(&path)
        .unwrap()
        .read_record(
            ColumnPos::new(32, 0),
            chunk_parser(ColumnPos::new(32, 0), &TestRegistry::default()),
        )
        .unwrap_err();
    assert!(
        matches!(err.kind, RegionErrorKind::WrongRegion { .. }),
        "{err}"
    );
}

#[test]
fn a_record_that_names_another_column_than_its_slot_is_unreadable() {
    let fixture = Fixture::new("record_position");
    let err = read_one(&fixture, ZLIB, &chunk_nbt(1, 0, Vec::new())).unwrap_err();
    assert!(
        matches!(
            err.kind,
            RegionErrorKind::Parse(ChunkError::WrongPosition { .. })
        ),
        "{err}"
    );
    assert!(err.to_string().contains("slot 0,0"), "{err}");
    assert!(err.to_string().contains("chunk 1,0"), "{err}");
}

#[test]
fn a_record_without_position_keys_reads_as_column_zero() {
    let fixture = Fixture::new("record_no_position");
    let mut root = chunk_nbt(0, 0, Vec::new());
    root.child_tags
        .retain(|(key, _)| key != "xPos" && key != "zPos");
    assert_eq!(
        read_one(&fixture, ZLIB, &root).unwrap().pos,
        ColumnPos::new(0, 0)
    );
}

#[test]
fn a_bad_file_name_is_rejected_before_any_bytes_are_read() {
    let err = RegionFile::open(Path::new("/nowhere/region.mca")).unwrap_err();
    assert!(matches!(err.kind, RegionErrorKind::FileName), "{err}");
}

#[test]
fn a_sector_past_the_end_of_the_file_is_an_error() {
    let fixture = Fixture::new("sector_out_of_bounds");
    let path = fixture.region(0, 0, &single_slot(NONE, &chunk_nbt(0, 0, Vec::new())));
    let mut bytes = std::fs::read(&path).unwrap();
    bytes[..4].copy_from_slice(&(900i32 << 8 | 1).to_be_bytes());
    std::fs::write(&path, bytes).unwrap();
    let err = RegionFile::open(&path)
        .unwrap()
        .read_record(
            ColumnPos::new(0, 0),
            chunk_parser(ColumnPos::new(0, 0), &TestRegistry::default()),
        )
        .unwrap_err();
    assert!(
        matches!(
            err.kind,
            RegionErrorKind::SectorOutOfBounds { sector: 900, .. }
        ),
        "{err}"
    );
}

#[test]
fn a_record_of_no_sectors_is_a_damaged_slot() {
    let fixture = Fixture::new("empty_record");
    let path = fixture.region(0, 0, &single_slot(NONE, &chunk_nbt(0, 0, Vec::new())));
    let mut bytes = std::fs::read(&path).unwrap();
    bytes[..4].copy_from_slice(&(2i32 << 8).to_be_bytes());
    std::fs::write(&path, bytes).unwrap();
    let region = RegionFile::open(&path).unwrap();
    assert!(
        region
            .damaged_slots()
            .any(|(pos, _)| pos == ColumnPos::new(0, 0))
    );
    let err = region
        .read_record(
            ColumnPos::new(0, 0),
            chunk_parser(ColumnPos::new(0, 0), &TestRegistry::default()),
        )
        .unwrap_err();
    assert!(
        matches!(err.kind, RegionErrorKind::NoSectors { .. }),
        "{err}"
    );
}

#[test]
fn the_index_formulas_match_the_reference() {
    assert_eq!(Blocks::index(0, 0, 0), 0);
    assert_eq!(Blocks::index(1, 0, 0), 1);
    assert_eq!(Blocks::index(0, 0, 1), 16);
    assert_eq!(Blocks::index(0, 1, 0), 256);
    assert_eq!(Blocks::index(15, 15, 15), 4095);
    assert_eq!(Blocks::ENTRY_COUNT, 4096);

    assert_eq!(Biomes::index(1, 0, 0), 1);
    assert_eq!(Biomes::index(0, 0, 1), 16);
    assert_eq!(Biomes::index(0, 1, 0), 256);
    assert_eq!(Biomes::index(15, 15, 15), 4095);
    assert_eq!(Biomes::ENTRY_COUNT, 4096);

    assert_eq!(NoiseBiomes::index(1, 0, 0), 1);
    assert_eq!(NoiseBiomes::index(0, 0, 1), 4);
    assert_eq!(NoiseBiomes::index(0, 1, 0), 16);
    assert_eq!(NoiseBiomes::index(3, 3, 3), 63);
    assert_eq!(NoiseBiomes::ENTRY_COUNT, 64);
}
