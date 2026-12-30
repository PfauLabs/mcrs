use std::collections::HashSet;
use std::sync::LazyLock;

use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol::{Decode, Encode, VarInt, record_packets};
use mcrs_minecraft_protocol_clientbound::packet_ids::v776 as clientbound_v776;
use mcrs_minecraft_protocol_clientbound::packet_ids::v777 as clientbound_v777;
use mcrs_minecraft_protocol_translation_776::State;

use crate::driver::hop_down;
use mcrs_minecraft_protocol_translation_core::Edits;
use mcrs_minecraft_protocol_translation_core::{
    Domain, Frame, HopContext, Phase, Records, Remap, Schema, SessionState, Settings,
};

const CELLS: usize = 4096;
const BIOME_CELLS: usize = 64;
const DIRECT_BITS: u32 = 15;

pub fn schema(protocol: i32) -> Schema {
    Schema::of(protocol).unwrap()
}

fn translate(id: i32, body: &[u8]) -> (i32, Vec<u8>) {
    let hop = HopContext::new(schema(777), schema(776)).unwrap();
    let mut state = SessionState::new(Settings::default());
    let mut buf = Vec::new();
    hop_down(
        &hop,
        &mut state,
        &mut State::default(),
        Phase::Game,
        Frame { id, body },
        Records {
            buf: &mut buf,
            edits: &mut Edits::default(),
        },
        &mut Vec::new(),
    )
    .unwrap();
    let mut records = record_packets(&buf);
    let mut packet = records.next().unwrap().unwrap();
    assert_eq!(records.next(), None, "one record");
    let id = VarInt::decode(&mut packet).unwrap().0;
    (id, packet.to_vec())
}

pub fn var_int(value: i32) -> Vec<u8> {
    let mut out = Vec::new();
    VarInt(value).encode(&mut out).unwrap();
    out
}

pub fn states() -> Remap {
    Remap::new(schema(777), schema(776), Domain::BlockState).unwrap()
}

pub fn pack(bits: u32, cells: &[u16]) -> Vec<u8> {
    let per_long = (64 / bits) as usize;
    cells
        .chunks(per_long)
        .flat_map(|chunk| {
            let word = chunk.iter().enumerate().fold(0u64, |word, (slot, cell)| {
                word | (u64::from(*cell) << (slot as u32 * bits))
            });
            word.to_be_bytes()
        })
        .collect()
}

fn unpack(bits: u32, bytes: &[u8], count: usize) -> Vec<u16> {
    let per_long = (64 / bits) as usize;
    let mask = (1u64 << bits) - 1;
    bytes
        .chunks(8)
        .flat_map(|word| {
            let word = u64::from_be_bytes(word.try_into().unwrap());
            (0..per_long).map(move |slot| ((word >> (slot as u32 * bits)) & mask) as u16)
        })
        .take(count)
        .collect()
}

pub fn single_biomes() -> Vec<u8> {
    [vec![0], var_int(1)].concat()
}

fn nbt(compound: &NbtCompound) -> Vec<u8> {
    let mut out = Vec::new();
    compound.encode(&mut out).unwrap();
    out
}

fn compound(fields: Vec<(&str, NbtTag)>) -> NbtCompound {
    NbtCompound {
        child_tags: fields
            .into_iter()
            .map(|(key, tag)| (key.to_owned(), tag))
            .collect(),
    }
}

fn string(text: &str) -> NbtTag {
    NbtTag::String(text.to_owned())
}

pub fn masks(sets: [&[u8]; 4]) -> Vec<u8> {
    sets.iter()
        .flat_map(|set| [var_int(set.len() as i32), set.to_vec()].concat())
        .collect()
}

pub fn no_arrays() -> Vec<u8> {
    [var_int(0), var_int(0)].concat()
}

pub fn chunk_body(sections: &[u8], entities: &[u8], count: i32, light: &[u8]) -> Vec<u8> {
    [
        1i32.to_be_bytes().to_vec(),
        (-2i32).to_be_bytes().to_vec(),
        var_int(0),
        var_int(sections.len() as i32),
        sections.to_vec(),
        var_int(count),
        entities.to_vec(),
        light.to_vec(),
    ]
    .concat()
}

fn long_form(set: &[u8]) -> Vec<u8> {
    set.chunks(8)
        .flat_map(|word| {
            let mut padded = [0u8; 8];
            padded[..word.len()].copy_from_slice(word);
            padded.iter().rev().copied().collect::<Vec<_>>()
        })
        .collect()
}

#[test]
fn light_masks_are_written_in_the_long_form() {
    let cases: [(&[u8], &[u8]); 5] = [
        (&[0xFF, 0x01], &[0, 0, 0, 0, 0, 0, 0x01, 0xFF]),
        (&[0x06, 0x3C], &[0, 0, 0, 0, 0, 0, 0x3C, 0x06]),
        (&[], &[]),
        (&[1, 2, 3, 4, 5, 6, 7, 8], &[8, 7, 6, 5, 4, 3, 2, 1]),
        (
            &[1, 2, 3, 4, 5, 6, 7, 8, 9],
            &[8, 7, 6, 5, 4, 3, 2, 1, 0, 0, 0, 0, 0, 0, 0, 9],
        ),
    ];
    for (bytes, longs) in cases {
        let body = [
            var_int(3),
            var_int(-4),
            masks([bytes, &[], &[0x80], &[]]),
            no_arrays(),
        ]
        .concat();
        let (id, translated) = translate(clientbound_v777::play_clientbound::LIGHT_UPDATE, &body);
        assert_eq!(id, clientbound_v776::play_clientbound::LIGHT_UPDATE);
        let expected = [
            var_int(3),
            var_int(-4),
            var_int(longs.len() as i32 / 8),
            longs.to_vec(),
            var_int(0),
            var_int(1),
            vec![0, 0, 0, 0, 0, 0, 0, 0x80],
            var_int(0),
            no_arrays(),
        ]
        .concat();
        assert_eq!(translated, expected, "{bytes:?}");
        assert_eq!(long_form(bytes), longs);
    }
}

#[test]
fn a_direct_palette_is_packed_again_with_15_bits() {
    let remap = states();
    let cells: Vec<u16> = (0..CELLS as u16).map(|cell| cell % 300 + 1).collect();
    let mapped: Vec<u16> = cells
        .iter()
        .map(|cell| remap.map(u32::from(*cell)).unwrap() as u16)
        .collect();
    assert!(mapped.iter().collect::<HashSet<_>>().len() > 256);
    let section = [
        vec![0x10, 0, 0, 0],
        vec![16],
        pack(16, &cells),
        single_biomes(),
    ]
    .concat();
    let light = [masks([&[], &[], &[], &[]]), no_arrays()].concat();
    let body = chunk_body(&section, &[], 0, &light);
    let (id, translated) = translate(
        clientbound_v777::play_clientbound::LEVEL_CHUNK_WITH_LIGHT,
        &body,
    );
    assert_eq!(
        id,
        clientbound_v776::play_clientbound::LEVEL_CHUNK_WITH_LIGHT
    );

    let header = 8 + 1;
    let data_len = var_int(0x1000 / 4 * 8 + 4 + 1 + 3).len();
    let data = &translated[header + data_len..];
    assert_eq!(&data[..5], &[0x10, 0, 0, 0, DIRECT_BITS as u8]);
    let longs = &data[5..5 + 1024 * 8];
    assert_eq!(unpack(DIRECT_BITS, longs, CELLS), mapped);
    assert_eq!(&data[5 + 1024 * 8..5 + 1024 * 8 + 2], &single_biomes()[..]);
}

#[test]
fn an_indirect_palette_keeps_its_data_and_maps_its_entries() {
    let remap = states();
    let palette = [0u16, 5, 9, 11];
    let indices: Vec<u16> = (0..CELLS as u16).map(|cell| cell % 4).collect();
    let section = [
        vec![0, 9, 0, 0],
        vec![4],
        var_int(4),
        palette
            .iter()
            .flat_map(|id| var_int(i32::from(*id)))
            .collect(),
        pack(4, &indices),
        single_biomes(),
    ]
    .concat();
    let light = [masks([&[], &[], &[], &[]]), no_arrays()].concat();
    let body = chunk_body(&section, &[], 0, &light);
    let (_, translated) = translate(
        clientbound_v777::play_clientbound::LEVEL_CHUNK_WITH_LIGHT,
        &body,
    );
    let expected = [
        vec![0, 9, 0, 0],
        vec![4],
        var_int(4),
        palette
            .iter()
            .flat_map(|id| var_int(remap.map(u32::from(*id)).unwrap() as i32))
            .collect(),
        pack(4, &indices),
        single_biomes(),
    ]
    .concat();
    let start = 9 + var_int(expected.len() as i32).len();
    assert_eq!(&translated[start..start + expected.len()], &expected[..]);
}

fn entity_nbt(body: &[u8]) -> NbtCompound {
    let mut input = body;
    NbtCompound::decode(&mut input).unwrap()
}

pub fn entity_chunk(data: &NbtCompound) -> Vec<u8> {
    let entity = [vec![0x21, 0, 5], var_int(7), nbt(data)].concat();
    let section = [vec![0, 0, 0, 0], vec![0], var_int(0), single_biomes()].concat();
    let light = [masks([&[], &[], &[], &[]]), no_arrays()].concat();
    chunk_body(&section, &entity, 1, &light)
}

fn translated_entity(data: &NbtCompound) -> NbtCompound {
    let (_, translated) = translate(
        clientbound_v777::play_clientbound::LEVEL_CHUNK_WITH_LIGHT,
        &entity_chunk(data),
    );
    let at = translated
        .windows(3)
        .position(|window| window == [0x21, 0, 5])
        .unwrap();
    entity_nbt(&translated[at + 3 + 1..])
}

#[test]
fn a_decorated_pot_gets_the_list_of_sherds() {
    let stack = |id: &str| NbtTag::Compound(compound(vec![("id", string(id))]));
    let data = compound(vec![(
        "sherds",
        NbtTag::Compound(compound(vec![
            ("back", stack("minecraft:angler_pottery_sherd")),
            ("front", stack("minecraft:arms_up_pottery_sherd")),
            ("left", string("minecraft:blade_pottery_sherd")),
        ])),
    )]);
    let expected = NbtTag::List(vec![
        string("minecraft:angler_pottery_sherd"),
        string("minecraft:blade_pottery_sherd"),
        string("minecraft:brick"),
        string("minecraft:arms_up_pottery_sherd"),
    ]);
    assert_eq!(translated_entity(&data).get("sherds"), Some(&expected));
}

#[test]
fn a_block_state_of_a_spawn_data_takes_the_26_2_form() {
    let state = NbtTag::Compound(compound(vec![
        ("id", string("minecraft:oak_stairs")),
        (
            "properties",
            NbtTag::Compound(compound(vec![("facing", string("east"))])),
        ),
    ]));
    let spawn = NbtTag::Compound(compound(vec![(
        "entity",
        NbtTag::Compound(compound(vec![
            ("id", string("minecraft:falling_block")),
            ("BlockState", state),
            ("DisplayState", string("minecraft:straw_bed")),
        ])),
    )]));
    let data = compound(vec![("SpawnData", spawn)]);
    let out = translated_entity(&data);
    let Some(NbtTag::Compound(spawn)) = out.get("SpawnData") else {
        panic!("spawn data");
    };
    let Some(NbtTag::Compound(entity)) = spawn.get("entity") else {
        panic!("entity");
    };
    let expected_stairs = NbtTag::Compound(compound(vec![
        ("Name", string("minecraft:oak_stairs")),
        (
            "Properties",
            NbtTag::Compound(compound(vec![("facing", string("east"))])),
        ),
    ]));
    assert_eq!(entity.get("BlockState"), Some(&expected_stairs));
    let expected_snow = NbtTag::Compound(compound(vec![
        ("Name", string("minecraft:snow")),
        (
            "Properties",
            NbtTag::Compound(compound(vec![("layers", string("3"))])),
        ),
    ]));
    assert_eq!(entity.get("DisplayState"), Some(&expected_snow));
}

#[test]
fn a_short_key_maps_only_in_an_id_position() {
    let data = |spawned: &str, passenger: &str, state: NbtTag, item: &str| {
        let passenger = NbtTag::Compound(compound(vec![("id", string(passenger))]));
        let entity = compound(vec![
            ("id", string(spawned)),
            ("Passengers", NbtTag::List(vec![passenger])),
            ("BlockState", state),
        ]);
        let spawn = compound(vec![("entity", NbtTag::Compound(entity))]);
        compound(vec![
            ("SpawnData", NbtTag::Compound(spawn)),
            (
                "Item",
                NbtTag::Compound(compound(vec![("id", string(item))])),
            ),
            ("final_state", string("straw_bed")),
        ])
    };
    let state = |fields| NbtTag::Compound(compound(fields));
    let sent = data(
        "cushion",
        ":poplar_boat",
        state(vec![("Name", string("straw_bed"))]),
        "shelf_mushroom",
    );
    let properties = compound(vec![("layers", string("3"))]);
    let expected = data(
        "minecraft:interaction",
        "minecraft:pale_oak_boat",
        state(vec![
            ("Name", string("minecraft:snow")),
            ("Properties", NbtTag::Compound(properties)),
        ]),
        "minecraft:cocoa_beans",
    );
    assert_eq!(translated_entity(&sent), expected);
}

#[test]
fn the_block_entity_packet_maps_like_the_chunk_entity() {
    let data = compound(vec![("sherds", NbtTag::Compound(compound(vec![])))]);
    let body = [vec![0; 8], var_int(7), nbt(&data)].concat();
    let (id, translated) = translate(clientbound_v777::play_clientbound::BLOCK_ENTITY_DATA, &body);
    assert_eq!(id, clientbound_v776::play_clientbound::BLOCK_ENTITY_DATA);
    let out = entity_nbt(&translated[9..]);
    let NbtTag::List(items) = out.get("sherds").unwrap() else {
        panic!("sherds list");
    };
    assert_eq!(items.len(), 4);
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, len: usize) -> &'a [u8] {
        let (head, rest) = self.0.split_at(len);
        self.0 = rest;
        head
    }

    fn skip_nbt(&mut self) {
        if self.0.first() == Some(&0) {
            self.take(1);
            return;
        }
        NbtCompound::decode(&mut self.0).unwrap();
    }

    fn var_int(&mut self) -> i32 {
        VarInt::decode(&mut self.0).unwrap().0
    }

    fn container(&mut self, cells: usize, indirect_max: u32, ids: usize) {
        let bits = u32::from(self.take(1)[0]);
        if bits == 0 {
            assert!((self.var_int() as usize) < ids);
            return;
        }
        let effective = if bits <= indirect_max {
            bits.max(if cells == CELLS { 4 } else { 1 })
        } else {
            bits
        };
        if bits <= indirect_max {
            for _ in 0..self.var_int() {
                assert!((self.var_int() as usize) < ids);
            }
        } else {
            assert_eq!(bits, if cells == CELLS { DIRECT_BITS } else { bits });
        }
        let per_long = (64 / effective) as usize;
        self.take(cells.div_ceil(per_long) * 8);
    }
}

fn check_chunk(body: &[u8]) {
    let mut reader = Reader(body);
    reader.take(8);
    for _ in 0..reader.var_int() {
        reader.var_int();
        let longs = reader.var_int() as usize;
        reader.take(longs * 8);
    }
    let data_len = reader.var_int() as usize;
    let mut data = Reader(reader.take(data_len));
    while !data.0.is_empty() {
        data.take(4);
        data.container(CELLS, 8, 32366);
        data.container(BIOME_CELLS, 3, 1 << 16);
    }
    for _ in 0..reader.var_int() {
        reader.take(3);
        reader.var_int();
        reader.skip_nbt();
    }
    for _ in 0..4 {
        let longs = reader.var_int() as usize;
        reader.take(longs * 8);
    }
    for _ in 0..2 {
        for _ in 0..reader.var_int() {
            assert_eq!(reader.var_int(), 2048);
            reader.take(2048);
        }
    }
    assert!(reader.0.is_empty(), "{} bytes extra", reader.0.len());
}

static CAPTURE: LazyLock<Vec<u8>> =
    LazyLock::new(|| std::fs::read(std::path::Path::new("tests/fixtures/chunks.cap")).unwrap());

fn capture_chunks(protocol: u32, light_id: i32) -> Vec<Vec<u8>> {
    let mut rest = CAPTURE.strip_prefix(b"MCRSCAP\x01").unwrap();
    let mut chunks = Vec::new();
    while !rest.is_empty() {
        let (head, tail) = rest.split_at(18);
        let length = u32::from_be_bytes(head[14..18].try_into().unwrap()) as usize;
        let (mut packet, tail) = tail.split_at(length);
        rest = tail;
        let record_protocol = u32::from_be_bytes(head[10..14].try_into().unwrap());
        if record_protocol == protocol
            && head[8] == 1
            && head[9] == 4
            && VarInt::decode(&mut packet).unwrap().0 == light_id
        {
            chunks.push(packet.to_vec());
        }
    }
    chunks
}

fn mask_bytes(body: &[u8], long_form: bool) -> Vec<Vec<u8>> {
    let mut reader = Reader(body);
    reader.take(8);
    for _ in 0..reader.var_int() {
        reader.var_int();
        let longs = reader.var_int() as usize;
        reader.take(longs * 8);
    }
    let data_len = reader.var_int() as usize;
    reader.take(data_len);
    for _ in 0..reader.var_int() {
        reader.take(3);
        reader.var_int();
        reader.skip_nbt();
    }
    (0..4)
        .map(|_| {
            let count = reader.var_int() as usize;
            reader.take(count * if long_form { 8 } else { 1 }).to_vec()
        })
        .collect()
}

#[test]
fn the_chunks_of_the_26_3_capture_decode_by_the_26_2_layout() {
    let chunks = capture_chunks(
        777,
        clientbound_v777::play_clientbound::LEVEL_CHUNK_WITH_LIGHT,
    );
    assert!(!chunks.is_empty());
    let reference = capture_chunks(
        776,
        clientbound_v776::play_clientbound::LEVEL_CHUNK_WITH_LIGHT,
    );
    assert!(!reference.is_empty());
    let coordinates = |body: &[u8]| (body[..4].to_vec(), body[4..8].to_vec());
    let mut compared = 0;
    for chunk in &chunks {
        let (id, translated) = translate(
            clientbound_v777::play_clientbound::LEVEL_CHUNK_WITH_LIGHT,
            chunk,
        );
        assert_eq!(
            id,
            clientbound_v776::play_clientbound::LEVEL_CHUNK_WITH_LIGHT
        );
        check_chunk(&translated);
        if let Some(same) = reference
            .iter()
            .find(|other| coordinates(other) == coordinates(&translated))
        {
            let translated_masks = mask_bytes(&translated, true);
            let reference_masks = mask_bytes(same, true);
            if translated_masks == reference_masks {
                compared += 1;
            }
        }
    }
    assert!(compared > 0, "no chunk has the same light masks");
}
