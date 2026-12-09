use crate::fixture::{
    DESERT, Fixture, PLAINS, ZLIB, chunk_at, container, quart_biomes, read_one,
    section_with_noise_biomes,
};
use mcrs_minecraft_anvil::ChunkError;
use mcrs_minecraft_chunk::SectionKind;
use mcrs_minecraft_chunk::section::NoiseBiomes;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_region_file::RegionErrorKind;

#[test]
fn a_section_reads_its_noise_biomes_at_the_quart_size() {
    let fixture = Fixture::new("noise_biomes_read");
    let mut entries = vec![0u16; NoiseBiomes::ENTRY_COUNT];
    entries[NoiseBiomes::index(0, 0, 0)] = 1;
    entries[NoiseBiomes::index(3, 3, 3)] = 1;
    entries[NoiseBiomes::index(1, 2, 3)] = 1;
    let section = section_with_noise_biomes(0, quart_biomes(&entries));
    let chunk = read_one(
        &fixture,
        ZLIB,
        &chunk_at("minecraft:terrain", vec![NbtTag::Compound(section)]),
    )
    .unwrap();
    let noise = chunk.sections[0].noise_biomes.as_ref().unwrap();
    assert_eq!(noise.get(0, 0, 0), Some(DESERT));
    assert_eq!(noise.get(3, 3, 3), Some(DESERT));
    assert_eq!(noise.get(1, 2, 3), Some(DESERT));
    assert_eq!(noise.get(2, 0, 0), Some(PLAINS));
    assert_eq!(noise.get(1, 2, 2), Some(PLAINS));
    assert!(chunk.sections[0].biomes.is_none());
}

#[test]
fn a_full_chunk_keeps_no_noise_biomes() {
    let fixture = Fixture::new("noise_biomes_full");
    let section = section_with_noise_biomes(0, quart_biomes(&[0; NoiseBiomes::ENTRY_COUNT]));
    let chunk = read_one(
        &fixture,
        ZLIB,
        &chunk_at("minecraft:full", vec![NbtTag::Compound(section)]),
    )
    .unwrap();
    assert!(chunk.sections[0].noise_biomes.is_none());
}

#[test]
fn a_malformed_noise_biomes_container_is_a_load_error() {
    let fixture = Fixture::new("noise_biomes_malformed");
    let short = container(
        vec![
            NbtTag::String("minecraft:plains".to_string()),
            NbtTag::String("minecraft:desert".to_string()),
        ],
        Some(vec![0, 0]),
    );
    for status in ["minecraft:terrain", "minecraft:full"] {
        let section = section_with_noise_biomes(0, short.clone());
        let err = read_one(
            &fixture,
            ZLIB,
            &chunk_at(status, vec![NbtTag::Compound(section)]),
        )
        .unwrap_err();
        assert!(
            matches!(
                err.kind,
                RegionErrorKind::Parse(ChunkError::DataLength {
                    field: "noise_biomes",
                    found: 2,
                    expected: 1,
                    bits: 1,
                    ..
                })
            ),
            "{status}: {err}"
        );
    }
}
