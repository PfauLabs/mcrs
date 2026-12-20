use std::borrow::Cow;

use mcrs_minecraft_chunk::SectionKind;
use mcrs_minecraft_chunk::section::{Blocks, NoiseBiomes};
use mcrs_minecraft_chunk::{Bits, PackedArray};
use mcrs_minecraft_protocol::configuration::{ClientboundRegistryData, Entry};
use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol::{Decode, Encode, VarInt, VarLong};
use mcrs_minecraft_protocol_clientbound::packet_ids::v777 as clientbound_v777;
use mcrs_minecraft_protocol_clientbound::packet_ids::v778 as clientbound_v778;
use mcrs_minecraft_protocol_translation_core::{Domain, Remap, Schema, Settings};
use mcrs_minecraft_random::QuartPos;
use mcrs_minecraft_random::zoom::{FiddleCache, cell_corners, obfuscate_seed};
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_voxel::BlockPos;

use crate::driver::{Driver, login_body, packet, var_int};

const CELLS: usize = Blocks::ENTRY_COUNT;
const QUARTS: usize = NoiseBiomes::ENTRY_COUNT;
const SECTION_COUNTS_BYTES: usize = 4;
const SINGLE_STATE_BYTES: usize = 2;
const SECTIONS: i32 = 2;

const CLAY_778: i32 = 9027;
const CLAY_777: i32 = 8616;
const BRITTLE_ICE_AGE_2_778: i32 = 17653;
const ICE_777: i32 = 8597;
const BRITTLE_ICE_BLOCK_778: i32 = 738;
const ICE_BLOCK_777: i32 = 326;
const CLAY_BLOCK_778: i32 = 334;
const CLAY_BLOCK_777: i32 = 330;

fn states() -> Remap {
    Remap::new(
        Schema::native(),
        Schema::of(777).unwrap(),
        Domain::BlockState,
    )
    .unwrap()
}

fn var_ints(values: &[i32]) -> Vec<u8> {
    values.iter().flat_map(|value| var_int(*value)).collect()
}

fn encoded(value: &impl Encode) -> Vec<u8> {
    let mut out = Vec::new();
    value.encode(&mut out).unwrap();
    out
}

fn registry(name: &str, entries: Vec<(String, NbtTag)>) -> Vec<u8> {
    let ids: Vec<String> = entries.iter().map(|(id, _)| id.clone()).collect();
    let entries = ids
        .iter()
        .zip(entries)
        .map(|(id, (_, tag))| Entry {
            id: ResourceLocation::read(id).unwrap(),
            data: Some(Cow::Owned(tag)),
        })
        .collect();
    let data = ClientboundRegistryData {
        registry: ResourceLocation::read(name).unwrap(),
        entries,
    };
    packet(
        clientbound_v778::configuration_clientbound::REGISTRY_DATA,
        &encoded(&data),
    )
}

fn level(seed: Option<i64>, min_y: i32, biome_count: usize) -> Driver {
    let selector = seed.map_or_else(Settings::default, |seed| {
        Settings::default().with_hashed_seed(seed)
    });
    let mut driver = Driver::configuration(selector);
    let dimension = NbtTag::Compound(NbtCompound {
        child_tags: vec![
            ("min_y".to_owned(), NbtTag::Int(min_y)),
            ("height".to_owned(), NbtTag::Int(16 * SECTIONS)),
        ],
    });
    let biomes = (0..biome_count)
        .map(|index| {
            (
                format!("minecraft:biome_{index}"),
                NbtTag::Compound(NbtCompound::new()),
            )
        })
        .collect();
    driver
        .send(&registry(
            "minecraft:dimension_type",
            vec![("minecraft:overworld".to_owned(), dimension)],
        ))
        .unwrap();
    driver
        .send(&registry("minecraft:worldgen/biome", biomes))
        .unwrap();
    let finish = packet(
        clientbound_v778::configuration_clientbound::FINISH_CONFIGURATION,
        &[],
    );
    driver.send(&finish).unwrap();
    driver
        .down(clientbound_v778::play_clientbound::LOGIN, &login_body(1))
        .unwrap();
    driver
}

fn packed(bits: u32, cells: &[u16]) -> Vec<u8> {
    PackedArray::pack_words(Bits::new(bits).unwrap(), cells, |&cell| u32::from(cell))
        .flat_map(i64::to_be_bytes)
        .collect()
}

fn chunk(x: i32, z: i32, sections: &[u8], tail: &[u8]) -> Vec<u8> {
    [
        x.to_be_bytes().to_vec(),
        z.to_be_bytes().to_vec(),
        var_ints(&[1, 4, 1]),
        0x0102_0304_0506_0708_i64.to_be_bytes().to_vec(),
        var_int(i32::try_from(sections.len()).unwrap()),
        sections.to_vec(),
        tail.to_vec(),
    ]
    .concat()
}

fn biome_section(cells: &[u16; CELLS]) -> Vec<u8> {
    let mut palette: Vec<u16> = cells.to_vec();
    palette.sort_unstable();
    palette.dedup();
    let indices: Vec<u16> = cells
        .iter()
        .map(|cell| u16::try_from(palette.binary_search(cell).unwrap()).unwrap())
        .collect();
    [
        vec![0, 0, 0, 0, 0],
        var_int(0),
        vec![8],
        var_int(i32::try_from(palette.len()).unwrap()),
        palette
            .iter()
            .flat_map(|entry| var_int(i32::from(*entry)))
            .collect(),
        packed(8, &indices),
    ]
    .concat()
}

fn biome_container(cells: &[u16; CELLS]) -> Vec<u8> {
    biome_section(cells)[SECTION_COUNTS_BYTES + SINGLE_STATE_BYTES..].to_vec()
}

fn read_var_int(input: &mut &[u8]) -> i32 {
    VarInt::decode(input).unwrap().0
}

fn take<'a>(input: &mut &'a [u8], count: usize) -> &'a [u8] {
    let (head, rest) = input.split_at_checked(count).unwrap();
    *input = rest;
    head
}

fn quarts_of(out: &[u8]) -> [u16; QUARTS] {
    let mut input = out;
    take(&mut input, 8);
    for _ in 0..read_var_int(&mut input) {
        read_var_int(&mut input);
        let longs = usize::try_from(read_var_int(&mut input)).unwrap();
        take(&mut input, longs * 8);
    }
    read_var_int(&mut input);
    take(&mut input, SECTION_COUNTS_BYTES);
    assert_eq!(
        take(&mut input, 1),
        [0],
        "the test sections hold one block state"
    );
    read_var_int(&mut input);
    biome_quarts(&mut input)
}

fn biome_quarts(input: &mut &[u8]) -> [u16; QUARTS] {
    let bits = take(input, 1)[0];
    let mut quarts = [0u16; QUARTS];
    if bits == 0 {
        quarts.fill(u16::try_from(read_var_int(input)).unwrap());
        return quarts;
    }
    let palette: Option<Vec<i32>> =
        (u32::from(bits) <= NoiseBiomes::MAX_INDIRECT_BITS).then(|| {
            (0..read_var_int(input))
                .map(|_| read_var_int(input))
                .collect()
        });
    let width = Bits::new(u32::from(bits)).unwrap();
    let words: Vec<i64> = take(input, PackedArray::packed_len(width, QUARTS) * 8)
        .as_chunks::<8>()
        .0
        .iter()
        .map(|word| i64::from_be_bytes(*word))
        .collect();
    PackedArray::new(width, &words, QUARTS)
        .unwrap()
        .unpack_into(&mut quarts)
        .unwrap();
    if let Some(palette) = palette {
        for quart in &mut quarts {
            *quart = u16::try_from(palette[usize::from(*quart)]).unwrap();
        }
    }
    quarts
}

fn translate_chunk(driver: &mut Driver, body: &[u8]) -> Vec<u8> {
    let mut records = driver
        .down(
            clientbound_v778::play_clientbound::LEVEL_CHUNK_WITH_LIGHT,
            body,
        )
        .unwrap();
    let (id, out) = records.pop().unwrap();
    assert_eq!(
        id,
        clientbound_v777::play_clientbound::LEVEL_CHUNK_WITH_LIGHT
    );
    assert!(records.is_empty());
    out
}

fn translated(id: i32, body: &[u8]) -> Vec<u8> {
    let mut records = Driver::play(Settings::default()).down(id, body).unwrap();
    let (_, out) = records.pop().unwrap();
    assert!(records.is_empty());
    out
}

#[test]
fn block_palettes_keep_their_entries_and_global_ids_keep_sixteen_bits() {
    let longs: Vec<u8> = (0..256 * 8).map(|byte| byte as u8).collect();
    let global = [u16::try_from(CLAY_778).unwrap(); CELLS];
    let low: Vec<u16> = (0..CELLS).map(|cell| (cell % 7) as u16).collect();
    let low_777: Vec<u16> = low
        .iter()
        .map(|&id| u16::try_from(states().get(u32::from(id)).unwrap()).unwrap())
        .collect();
    let sections = [
        (
            [&[12][..], &packed(12, &low)].concat(),
            [&[12][..], &packed(12, &low_777)].concat(),
        ),
        (
            [&[4, 2, 0][..], &var_int(CLAY_778), &longs].concat(),
            [&[4, 2, 0][..], &var_int(CLAY_777), &longs].concat(),
        ),
        (
            [&[16][..], &packed(16, &global)].concat(),
            [
                &[16][..],
                &packed(16, &[u16::try_from(CLAY_777).unwrap(); CELLS]),
            ]
            .concat(),
        ),
    ];
    let section = |blocks: &[u8]| [&[0x10, 0, 0, 0][..], blocks, &[0, 7]].concat();
    let input: Vec<u8> = sections
        .iter()
        .flat_map(|(blocks, _)| section(blocks))
        .collect();
    let expected: Vec<u8> = sections
        .iter()
        .flat_map(|(_, blocks)| section(blocks))
        .collect();
    let tail = [0, 1, 2, 3];

    assert_eq!(
        translate_chunk(&mut level(Some(5), -64, 64), &chunk(3, -2, &input, &tail)),
        chunk(3, -2, &expected, &tail)
    );
}

fn zoomed(seed: i64, cx: i32, bottom: i32, cz: i32) -> ([u16; CELLS], [u16; QUARTS]) {
    let origin = QuartPos::new(4 * cx - 1, (bottom >> 2) - 1, 4 * cz - 1);
    let noise = |quart: QuartPos| {
        u16::try_from((quart.y - origin.y) * 36 + (quart.z - origin.z) * 6 + (quart.x - origin.x))
            .unwrap()
    };
    let mut cache = FiddleCache::default();
    cache.begin(seed, [origin.x, origin.y, origin.z], [6, 6, 6]);
    let mut cells = [0u16; CELLS];
    for (index, cell) in cells.iter_mut().enumerate() {
        let index = i32::try_from(index).unwrap();
        let pos = BlockPos::new(
            16 * cx + (index & 15),
            bottom + (index >> 8),
            16 * cz + ((index >> 4) & 15),
        );
        *cell = cache
            .cell_terms(pos)
            .nearest(&cell_corners(pos, noise), pos);
    }
    let mut quarts = [0u16; QUARTS];
    for (index, quart) in (0..).zip(&mut quarts) {
        *quart = noise(QuartPos::new(
            origin.x + 1 + (index & 3),
            origin.y + 1 + (index >> 4),
            origin.z + 1 + ((index >> 2) & 3),
        ));
    }
    (cells, quarts)
}

#[test]
fn each_quart_takes_the_biome_that_the_zoom_of_the_generation_gave_it() {
    let (cx, cz, min_y) = (3, -2, -64);
    let seed = obfuscate_seed(42);
    let (cells, expected) = zoomed(seed, cx, min_y, cz);

    let quarts = quarts_of(&translate_chunk(
        &mut level(Some(seed), min_y, 256),
        &chunk(cx, cz, &biome_section(&cells), &[]),
    ));

    assert_eq!(quarts, expected);
}

#[test]
fn uniform_cells_keep_their_biome_and_mixed_cells_take_the_centre_without_a_seed() {
    let mut cells = [0u16; CELLS];
    for (index, cell) in cells.iter_mut().enumerate() {
        *cell = u16::try_from(index >> 10).unwrap();
    }
    cells[Blocks::index(2, 2, 2)] = 9;
    cells[Blocks::index(1, 0, 3)] = 8;
    let mut expected = [0u16; QUARTS];
    for (index, quart) in expected.iter_mut().enumerate() {
        *quart = u16::try_from(index >> 4).unwrap();
    }
    expected[0] = 9;

    for seed in [None, Some(42)] {
        let quarts = quarts_of(&translate_chunk(
            &mut level(seed, 0, 64),
            &chunk(0, 0, &biome_section(&cells), &[]),
        ));
        if seed.is_none() {
            assert_eq!(quarts, expected, "without a seed");
        } else {
            assert_eq!(quarts[1..], expected[1..], "uniform cells with a seed");
        }
    }
}

#[test]
fn level_events_map_their_id_and_their_block_state() {
    let event =
        |id: i32, data: i32| [&id.to_be_bytes()[..], &[9; 8], &data.to_be_bytes(), &[1]].concat();
    for (source, target) in [
        (event(1056, 3), event(1040, 3)),
        (event(1058, 0), event(1041, 0)),
        (event(2001, CLAY_778), event(2001, CLAY_777)),
        (event(1000, CLAY_778), event(1000, CLAY_778)),
    ] {
        assert_eq!(
            translated(clientbound_v778::play_clientbound::LEVEL_EVENT, &source),
            target
        );
    }
}

#[test]
fn block_update_maps_the_state_and_keeps_the_position() {
    let position = [0, 0, 0, 1, 2, 3, 4, 5];
    for (state, expected) in [
        (BRITTLE_ICE_AGE_2_778, ICE_777),
        (CLAY_778, CLAY_777),
        (0, 0),
    ] {
        let body = [&position[..], &var_int(state)].concat();
        assert_eq!(
            translated(clientbound_v778::play_clientbound::BLOCK_UPDATE, &body),
            [&position[..], &var_int(expected)].concat()
        );
    }
}

#[test]
fn section_blocks_update_maps_the_state_of_each_entry_and_keeps_the_local_position() {
    let entry = |state: i32, local: i64| encoded(&VarLong((i64::from(state) << 12) | local));
    let section = [9u8; 8];
    let build = |first: i32, second: i32| {
        [
            &section[..],
            &var_int(2),
            &entry(first, 0x123),
            &entry(second, 0xFFF),
        ]
        .concat()
    };

    assert_eq!(
        translated(
            clientbound_v778::play_clientbound::SECTION_BLOCKS_UPDATE,
            &build(BRITTLE_ICE_AGE_2_778, CLAY_778)
        ),
        build(ICE_777, CLAY_777)
    );
}

#[test]
fn block_event_maps_the_block_id_and_keeps_the_rest() {
    let head = [7u8; 10];
    for (block, expected) in [
        (BRITTLE_ICE_BLOCK_778, ICE_BLOCK_777),
        (CLAY_BLOCK_778, CLAY_BLOCK_777),
    ] {
        assert_eq!(
            translated(
                clientbound_v778::play_clientbound::BLOCK_EVENT,
                &[&head[..], &var_int(block)].concat()
            ),
            [&head[..], &var_int(expected)].concat()
        );
    }
}

#[test]
fn chunks_biomes_maps_each_section_by_the_witness_at_its_height() {
    let (cx, cz, min_y) = (3, -2, -64);
    let seed = obfuscate_seed(42);
    let sections: Vec<_> = (0..SECTIONS)
        .map(|index| zoomed(seed, cx, min_y + 16 * index, cz))
        .collect();
    let containers: Vec<u8> = sections
        .iter()
        .flat_map(|(cells, _)| biome_container(cells))
        .collect();
    let position = (i64::from(cz) << 32) | (i64::from(cx) & 0xFFFF_FFFF);
    let body = |array: &[u8]| {
        [
            var_int(1),
            position.to_be_bytes().to_vec(),
            var_int(i32::try_from(array.len()).unwrap()),
            array.to_vec(),
        ]
        .concat()
    };

    let mut driver = level(Some(seed), min_y, 256);
    let mut records = driver
        .down(
            clientbound_v778::play_clientbound::CHUNKS_BIOMES,
            &body(&containers),
        )
        .unwrap();
    let (id, out) = records.pop().unwrap();
    assert_eq!(id, clientbound_v777::play_clientbound::CHUNKS_BIOMES);
    let mut input = &out[..];
    assert_eq!(read_var_int(&mut input), 1);
    assert_eq!(take(&mut input, 8), position.to_be_bytes());
    let len = usize::try_from(read_var_int(&mut input)).unwrap();
    assert_eq!(input.len(), len);
    for (_, expected) in &sections {
        assert_eq!(biome_quarts(&mut input), *expected);
    }
    assert!(input.is_empty());
    assert_eq!(
        (driver.counters().dropped, driver.counters().degraded),
        (0, 0)
    );

    let first = biome_container(&sections[0].0);
    for bad in [first, [&containers[..], &[0]].concat()] {
        let mut driver = level(Some(seed), min_y, 256);
        assert!(
            driver
                .down(
                    clientbound_v778::play_clientbound::CHUNKS_BIOMES,
                    &body(&bad)
                )
                .is_err()
        );
    }
}
