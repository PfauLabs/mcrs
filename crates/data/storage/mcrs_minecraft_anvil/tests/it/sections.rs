use crate::fixture::{
    AIR, DESERT, Fixture, OAK_LOG_Y, PLAINS, STONE, TestRegistry, ZLIB, block, block_with,
    chunk_nbt, container, numbered, pack, read_one, read_with, section,
};
use mcrs_minecraft_anvil::ChunkError;
use mcrs_minecraft_chunk::PalettedContainer::Homogeneous;
use mcrs_minecraft_chunk::SectionKind;
use mcrs_minecraft_chunk::section::{Biomes, Blocks};
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_region_file::RegionErrorKind;

#[test]
fn every_cell_holds_its_resolved_id() {
    let fixture = Fixture::new("remap");
    let mut entries = vec![0u16; Blocks::ENTRY_COUNT];
    entries[Blocks::index(1, 0, 0)] = 1;
    entries[Blocks::index(0, 0, 1)] = 2;
    entries[Blocks::index(15, 15, 15)] = 2;
    let root = chunk_nbt(
        0,
        0,
        vec![NbtTag::Compound(section(
            0,
            container(
                vec![
                    NbtTag::Compound(block("minecraft:air")),
                    NbtTag::Compound(block("minecraft:stone")),
                    NbtTag::Compound(block_with("minecraft:oak_log", "axis", "y")),
                ],
                Some(pack(&entries, 4)),
            ),
        ))],
    );
    let chunk = read_one(&fixture, ZLIB, &root).unwrap();
    let blocks = chunk.sections[0].block_states.as_ref().unwrap();

    let ids = [AIR, STONE, OAK_LOG_Y];
    let mut index = 0;
    blocks.for_each(|cell| {
        assert_eq!(cell, ids[entries[index] as usize], "cell {index}");
        index += 1;
    });
    assert_eq!(index, Blocks::ENTRY_COUNT);
}

#[test]
fn a_uniform_container_holds_its_value_in_every_cell() {
    let fixture = Fixture::new("remap_uniform");
    let root = chunk_nbt(
        0,
        0,
        vec![NbtTag::Compound(section(
            0,
            container(vec![NbtTag::Compound(block("minecraft:stone"))], None),
        ))],
    );
    let chunk = read_one(&fixture, ZLIB, &root).unwrap();
    let blocks = chunk.sections[0].block_states.as_ref().unwrap();
    let mut cells = 0;
    blocks.for_each(|cell| {
        assert_eq!(cell, STONE);
        cells += 1;
    });
    assert_eq!(cells, Blocks::ENTRY_COUNT);
}

#[test]
fn an_unknown_key_in_a_palette_entry_is_a_loud_error() {
    let fixture = Fixture::new("palette_unknown_key");
    let mut entry = block("minecraft:stone");
    entry.put_int("Weight", 3);
    let root = chunk_nbt(
        0,
        0,
        vec![NbtTag::Compound(section(
            0,
            container(vec![NbtTag::Compound(entry)], None),
        ))],
    );
    let err = read_one(&fixture, ZLIB, &root).unwrap_err();
    assert!(
        matches!(err.kind, RegionErrorKind::Parse(ChunkError::Nbt(_))),
        "{err}"
    );
    assert!(err.to_string().contains("Weight"), "{err}");
}

#[test]
fn an_unresolvable_palette_entry_is_a_loud_error() {
    let fixture = Fixture::new("resolve_unknown");
    let root = chunk_nbt(
        0,
        0,
        vec![NbtTag::Compound(section(
            0,
            container(vec![NbtTag::Compound(block("modded:widget"))], None),
        ))],
    );
    let err = read_one(&fixture, ZLIB, &root).unwrap_err();
    assert!(
        matches!(&err.kind, RegionErrorKind::Parse(ChunkError::UnknownPaletteEntry { name }) if name == "modded:widget"),
        "{err}"
    );
}

#[test]
fn a_single_value_section_with_data_is_a_loud_error() {
    let fixture = Fixture::new("single_value_data");
    let root = chunk_nbt(
        0,
        0,
        vec![NbtTag::Compound(section(
            0,
            container(
                vec![NbtTag::Compound(block("minecraft:stone"))],
                Some(vec![0i64; 256]),
            ),
        ))],
    );
    let err = read_one(&fixture, ZLIB, &root).unwrap_err();
    assert!(
        matches!(
            err.kind,
            RegionErrorKind::Parse(ChunkError::UnexpectedData { .. })
        ),
        "{err}"
    );
}

#[test]
fn a_global_palette_section_is_stored_at_its_own_width() {
    let fixture = Fixture::new("global_palette");
    let palette: Vec<NbtTag> = (0..300)
        .map(|i| NbtTag::Compound(block(&format!("minecraft:block_{i}"))))
        .collect();
    let mut entries = vec![0u16; Blocks::ENTRY_COUNT];
    entries[Blocks::index(0, 0, 0)] = 299;
    entries[Blocks::index(3, 4, 5)] = 256;
    entries[Blocks::index(15, 15, 15)] = 137;

    let root = chunk_nbt(
        0,
        0,
        vec![NbtTag::Compound(section(
            0,
            container(palette, Some(pack(&entries, 9))),
        ))],
    );
    let registry = TestRegistry::default();
    let chunk = read_with(&fixture, ZLIB, &root, &registry).unwrap();
    assert_eq!(registry.asked.get(), 300, "every palette entry is resolved");
    let blocks = chunk.sections[0].block_states.as_ref().unwrap();
    assert_eq!(blocks.get(0, 0, 0), Some(numbered(299)));
    assert_eq!(blocks.get(3, 4, 5), Some(numbered(256)));
    assert_eq!(blocks.get(15, 15, 15), Some(numbered(137)));
    assert_eq!(blocks.get(1, 0, 0), Some(numbered(0)));
}

#[test]
fn a_biome_container_of_the_old_entry_count_is_a_load_error() {
    let fixture = Fixture::new("biome_old_entry_count");
    let mut s = section(
        0,
        container(vec![NbtTag::Compound(block("minecraft:stone"))], None),
    );
    s.put_component(
        "biomes",
        container(
            vec![
                NbtTag::String("minecraft:plains".to_string()),
                NbtTag::String("minecraft:desert".to_string()),
            ],
            Some(vec![0i64; 1]),
        ),
    );

    let err = read_one(&fixture, ZLIB, &chunk_nbt(0, 0, vec![NbtTag::Compound(s)])).unwrap_err();
    assert!(
        matches!(
            err.kind,
            RegionErrorKind::Parse(ChunkError::DataLength {
                found: 1,
                expected: 64,
                bits: 1,
                ..
            })
        ),
        "{err}"
    );
}

#[test]
fn a_missing_data_array_is_an_error_not_an_empty_section() {
    let fixture = Fixture::new("missing_data");
    let root = chunk_nbt(
        0,
        0,
        vec![NbtTag::Compound(section(
            0,
            container(
                vec![
                    NbtTag::Compound(block("minecraft:air")),
                    NbtTag::Compound(block("minecraft:stone")),
                ],
                None,
            ),
        ))],
    );
    let err = read_one(&fixture, ZLIB, &root).unwrap_err();
    assert!(
        matches!(
            err.kind,
            RegionErrorKind::Parse(ChunkError::MissingData { bits: 4, .. })
        ),
        "{err}"
    );
}

#[test]
fn a_256_entry_palette_is_stored_at_eight_bits() {
    let fixture = Fixture::new("eight_bits");
    let palette: Vec<NbtTag> = (0..256)
        .map(|i| NbtTag::Compound(block(&format!("minecraft:block_{i}"))))
        .collect();
    let mut entries = vec![0u16; Blocks::ENTRY_COUNT];
    entries[Blocks::index(0, 0, 0)] = 255;
    entries[Blocks::index(9, 0, 0)] = 200;
    entries[Blocks::index(15, 15, 15)] = 1;

    let root = chunk_nbt(
        0,
        0,
        vec![NbtTag::Compound(section(
            0,
            container(palette, Some(pack(&entries, 8))),
        ))],
    );
    let chunk = read_one(&fixture, ZLIB, &root).unwrap();
    let blocks = chunk.sections[0].block_states.as_ref().unwrap();
    assert_eq!(blocks.get(0, 0, 0), Some(numbered(255)));
    assert_eq!(blocks.get(9, 0, 0), Some(numbered(200)));
    assert_eq!(blocks.get(15, 15, 15), Some(numbered(1)));
    assert_eq!(blocks.get(1, 0, 0), Some(numbered(0)));
}

#[test]
fn a_palette_too_large_to_index_is_a_loud_error() {
    let fixture = Fixture::new("palette_too_large");
    let palette: Vec<NbtTag> = (0..=u32::from(u16::MAX) + 1)
        .map(|i| NbtTag::Compound(block(&format!("b{i}"))))
        .collect();
    let root = chunk_nbt(
        0,
        0,
        vec![NbtTag::Compound(section(0, container(palette, None)))],
    );
    let err = read_one(&fixture, ZLIB, &root).unwrap_err();
    assert!(
        matches!(
            err.kind,
            RegionErrorKind::Parse(ChunkError::PaletteTooLarge { len: 65537, .. })
        ),
        "{err}"
    );
}

#[test]
fn an_empty_palette_is_a_loud_error() {
    let fixture = Fixture::new("empty_palette");
    let root = chunk_nbt(
        0,
        0,
        vec![NbtTag::Compound(section(0, container(Vec::new(), None)))],
    );
    let err = read_one(&fixture, ZLIB, &root).unwrap_err();
    assert!(
        matches!(
            err.kind,
            RegionErrorKind::Parse(ChunkError::EmptyPalette { .. })
        ),
        "{err}"
    );
}

#[test]
fn a_data_array_of_the_wrong_length_is_an_error() {
    let fixture = Fixture::new("data_length");
    let root = chunk_nbt(
        0,
        0,
        vec![NbtTag::Compound(section(
            0,
            container(
                vec![
                    NbtTag::Compound(block("minecraft:air")),
                    NbtTag::Compound(block("minecraft:stone")),
                ],
                Some(vec![0i64; 255]),
            ),
        ))],
    );
    let err = read_one(&fixture, ZLIB, &root).unwrap_err();
    assert!(
        matches!(
            err.kind,
            RegionErrorKind::Parse(ChunkError::DataLength {
                found: 255,
                expected: 256,
                bits: 4,
                ..
            })
        ),
        "{err}"
    );
}

#[test]
fn a_palette_index_past_the_palette_is_an_error() {
    let fixture = Fixture::new("palette_index");
    let mut entries = vec![0u16; Blocks::ENTRY_COUNT];
    entries[Blocks::index(2, 0, 0)] = 5;
    let root = chunk_nbt(
        0,
        0,
        vec![NbtTag::Compound(section(
            0,
            container(
                vec![
                    NbtTag::Compound(block("minecraft:air")),
                    NbtTag::Compound(block("minecraft:stone")),
                ],
                Some(pack(&entries, 4)),
            ),
        ))],
    );
    let err = read_one(&fixture, ZLIB, &root).unwrap_err();
    assert!(
        matches!(
            err.kind,
            RegionErrorKind::Parse(ChunkError::PaletteIndex {
                index: 5,
                len: 2,
                ..
            })
        ),
        "{err}"
    );
}

fn air_and_stone() -> Vec<NbtTag> {
    vec![
        NbtTag::Compound(block("minecraft:air")),
        NbtTag::Compound(block("minecraft:stone")),
    ]
}

fn container_holding(palette: Vec<NbtTag>, data: NbtTag) -> NbtCompound {
    let mut c = container(palette, None);
    c.put("data", data);
    c
}

#[test]
fn block_data_in_another_array_or_a_list_reads_one_word_per_element() {
    let fixture = Fixture::new("block_data_by_element");
    let stored = [
        ("a long array", NbtTag::LongArray(vec![1; 256])),
        ("an int array", NbtTag::IntArray(vec![1; 256])),
        (
            "a byte array",
            NbtTag::ByteArray(vec![1u8; 256].into_boxed_slice()),
        ),
        ("a list of ints", NbtTag::List(vec![NbtTag::Int(1); 256])),
        (
            "a list of doubles",
            NbtTag::List(vec![NbtTag::Double(1.9); 256]),
        ),
    ];
    for (shape, value) in stored {
        let states = container_holding(air_and_stone(), value);
        let root = chunk_nbt(0, 0, vec![NbtTag::Compound(section(0, states))]);
        let chunk = read_one(&fixture, ZLIB, &root).unwrap_or_else(|err| panic!("{shape}: {err}"));
        let blocks = chunk.sections[0].block_states.as_ref().unwrap();
        for index in 0..Blocks::ENTRY_COUNT {
            let (x, y, z) = (index & 15, index >> 8, index >> 4 & 15);
            let expected = if x == 0 { STONE } else { AIR };
            assert_eq!(
                blocks.get(x, y, z),
                Some(expected),
                "{shape} at {x},{y},{z}"
            );
        }
    }
}

#[test]
fn biome_data_widens_each_element_as_a_signed_number() {
    let fixture = Fixture::new("biome_data_by_element");
    let stored = [
        ("a long array", NbtTag::LongArray(vec![-2; 64])),
        ("an int array", NbtTag::IntArray(vec![-2; 64])),
        ("a byte array", NbtTag::ByteArray(Box::new([0xfe; 64]))),
        (
            "a list of shorts",
            NbtTag::List(vec![NbtTag::Short(-2); 64]),
        ),
        (
            "a list of doubles",
            NbtTag::List(vec![NbtTag::Double(-2.7); 64]),
        ),
    ];
    for (shape, value) in stored {
        let mut s = section(
            0,
            container(vec![NbtTag::Compound(block("minecraft:stone"))], None),
        );
        let palette = vec![
            NbtTag::String("minecraft:plains".to_string()),
            NbtTag::String("minecraft:desert".to_string()),
        ];
        s.put_component("biomes", container_holding(palette, value));
        let chunk = read_one(&fixture, ZLIB, &chunk_nbt(0, 0, vec![NbtTag::Compound(s)]))
            .unwrap_or_else(|err| panic!("{shape}: {err}"));
        let biomes = chunk.sections[0].biomes.as_ref().unwrap();
        for index in 0..Biomes::ENTRY_COUNT {
            let (x, y, z) = (index & 15, index >> 8, index >> 4 & 15);
            let expected = if index % 64 == 0 { PLAINS } else { DESERT };
            assert_eq!(
                biomes.get(x, y, z),
                Some(expected),
                "{shape} at {x},{y},{z}"
            );
        }
    }
}

#[test]
fn packed_data_that_is_no_list_of_numbers_reads_as_absent() {
    let fixture = Fixture::new("packed_data_malformed");
    let malformed = [
        NbtTag::String("not a long stream".to_string()),
        NbtTag::Int(7),
        NbtTag::Compound(NbtCompound::new()),
        NbtTag::List(vec![NbtTag::String("x".to_string())]),
        NbtTag::List(vec![NbtTag::Long(1), NbtTag::String("x".to_string())]),
    ];
    for value in malformed {
        let needed = container_holding(air_and_stone(), value.clone());
        let root = chunk_nbt(0, 0, vec![NbtTag::Compound(section(0, needed))]);
        let err = read_one(&fixture, ZLIB, &root).unwrap_err();
        assert!(
            matches!(
                err.kind,
                RegionErrorKind::Parse(ChunkError::MissingData { bits: 4, .. })
            ),
            "{value:?}: {err}"
        );

        let stone = vec![NbtTag::Compound(block("minecraft:stone"))];
        let unneeded = container_holding(stone, value.clone());
        let root = chunk_nbt(0, 0, vec![NbtTag::Compound(section(1, unneeded))]);
        let chunk =
            read_one(&fixture, ZLIB, &root).unwrap_or_else(|err| panic!("{value:?}: {err}"));
        assert_eq!(chunk.sections[0].y, 1, "{value:?}");
        assert_eq!(
            chunk.sections[0].block_states,
            Some(Homogeneous(STONE)),
            "{value:?}"
        );
    }
}
