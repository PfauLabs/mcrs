use crate::fixture::{Fixture, STONE, ZLIB, block, chunk_nbt, container, read_one, section};
use mcrs_minecraft_anvil::{ChunkError, LIGHT_BYTES};
use mcrs_minecraft_chunk::PalettedContainer::Homogeneous;
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_region_file::RegionErrorKind;

#[test]
fn a_section_outside_any_height_range_keeps_its_light() {
    let fixture = Fixture::new("out_of_range");
    let mut light = vec![0u8; LIGHT_BYTES];
    light[0] = 0x0f;
    let mut s = section(
        120,
        container(vec![NbtTag::Compound(block("minecraft:air"))], None),
    );
    s.put("SkyLight", NbtTag::ByteArray(light.into_boxed_slice()));

    let chunk = read_one(&fixture, ZLIB, &chunk_nbt(0, 0, vec![NbtTag::Compound(s)])).unwrap();
    assert_eq!(chunk.sections[0].y, 120);
    let sky = chunk.sections[0].sky_light.as_ref().unwrap();
    assert_eq!(sky.get(0, 0, 0), 15);
    assert_eq!(sky.get(1, 0, 0), 0);
}

#[test]
fn light_arrays_must_be_2048_bytes() {
    let fixture = Fixture::new("light_length");
    let mut s = section(
        0,
        container(vec![NbtTag::Compound(block("minecraft:air"))], None),
    );
    s.put(
        "BlockLight",
        NbtTag::ByteArray(vec![0u8; 100].into_boxed_slice()),
    );
    let err = read_one(&fixture, ZLIB, &chunk_nbt(0, 0, vec![NbtTag::Compound(s)])).unwrap_err();
    assert!(
        matches!(
            err.kind,
            RegionErrorKind::Parse(ChunkError::LightLength { found: 100, .. })
        ),
        "{err}"
    );
}

fn chunk_with_block_light(value: NbtTag) -> NbtCompound {
    let mut sky = vec![0u8; LIGHT_BYTES];
    sky[0] = 0x0f;
    let mut first = NbtCompound::new();
    first.put_byte("Y", 0);
    first.put("BlockLight", value);
    first.put("SkyLight", NbtTag::ByteArray(sky.into_boxed_slice()));
    first.put_component(
        "block_states",
        container(vec![NbtTag::Compound(block("minecraft:stone"))], None),
    );
    let second = section(
        1,
        container(vec![NbtTag::Compound(block("minecraft:air"))], None),
    );
    chunk_nbt(
        0,
        0,
        vec![NbtTag::Compound(first), NbtTag::Compound(second)],
    )
}

fn assert_block_light_is_absent(fixture: &Fixture, stored: Vec<(&str, NbtTag)>) {
    for (shape, value) in stored {
        let chunk = read_one(fixture, ZLIB, &chunk_with_block_light(value))
            .unwrap_or_else(|err| panic!("{shape}: {err}"));
        assert_eq!(chunk.sections.len(), 2, "{shape}");
        let first = &chunk.sections[0];
        assert_eq!(first.block_light, None, "{shape}");
        let sky = first
            .sky_light
            .as_ref()
            .unwrap_or_else(|| panic!("{shape}"));
        assert_eq!(sky.get(0, 0, 0), 15, "{shape}");
        assert_eq!(first.block_states, Some(Homogeneous(STONE)), "{shape}");
        assert_eq!(chunk.sections[1].y, 1, "{shape}");
    }
}

#[test]
fn light_that_is_no_collection_reads_as_absent() {
    let fixture = Fixture::new("light_no_collection");
    assert_block_light_is_absent(
        &fixture,
        vec![
            ("a string", NbtTag::String("bright".to_string())),
            ("an int", NbtTag::Int(7)),
            ("a compound", NbtTag::Compound(NbtCompound::new())),
        ],
    );
}
