use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_protocol::Encode;
use mcrs_minecraft_protocol::bytes::Bytes;
use mcrs_minecraft_protocol::frame::PacketFrame;
use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol::table::row_of;
use mcrs_minecraft_protocol::{ConnectionState, PacketSide};
use mcrs_minecraft_protocol_clientbound::packet_ids as clientbound_ids;
use mcrs_minecraft_protocol_clientbound::packet_ids::v777 as clientbound_v777;
use mcrs_minecraft_protocol_clientbound::packet_ids::v778 as clientbound_v778;
use mcrs_minecraft_protocol_field::EntityDataKind;
use mcrs_minecraft_protocol_layout::layouts;
use mcrs_minecraft_protocol_serverbound::packet_ids::v776 as serverbound_v776;
use mcrs_minecraft_protocol_serverbound::packet_ids::v778 as serverbound_v778;
use mcrs_minecraft_protocol_translation::TranslationBuffers;
use mcrs_minecraft_protocol_translation::{Hop, Selector, up};
use mcrs_minecraft_protocol_translation_core::{Phase, Settings};
use mcrs_test_alloc::allocations;

use crate::pipeline::{Pipeline, ZOMBIE, packet, registry_id, spawn, var_int};

const UNKNOWN: i32 = 99;

fn explosion(item: &str) -> Vec<u8> {
    let sound = registry_id(
        778,
        "minecraft:sound_event",
        "minecraft:entity.generic.explode",
    );
    packet(
        clientbound_v778::play_clientbound::EXPLODE,
        &[
            vec![0; 32],
            vec![1],
            var_int(registry_id(
                778,
                "minecraft:particle_type",
                "minecraft:item",
            )),
            var_int(1),
            var_int(registry_id(778, "minecraft:item", item)),
            var_int(0),
            var_int(0),
            vec![1],
            var_int(sound + 1),
            var_int(0),
        ]
        .concat(),
    )
}

fn merchant_offer() -> Vec<u8> {
    let emerald = registry_id(778, "minecraft:item", "minecraft:emerald");
    packet(
        clientbound_v778::play_clientbound::MERCHANT_OFFERS,
        &[
            var_int(3),
            var_int(1),
            var_int(registry_id(778, "minecraft:item", "minecraft:stone")),
            var_int(3),
            var_int(1),
            var_int(registry_id(
                778,
                "minecraft:data_component_type",
                "minecraft:map_id",
            )),
            var_int(7),
            var_int(5),
            var_int(emerald),
            vec![0, 0],
            vec![0, 0],
            [1i32, 4, 2, 0].map(i32::to_be_bytes).concat(),
            0.05f32.to_be_bytes().to_vec(),
            0i32.to_be_bytes().to_vec(),
            var_int(2),
            var_int(10),
            vec![1, 0],
        ]
        .concat(),
    )
}

fn award_stats() -> Vec<u8> {
    packet(
        clientbound_v778::play_clientbound::AWARD_STATS,
        &[
            var_int(1),
            var_int(registry_id(778, "minecraft:stat_type", "minecraft:mined")),
            var_int(registry_id(778, "minecraft:block", "minecraft:stone")),
            var_int(4),
        ]
        .concat(),
    )
}

fn string_field(name: &str, value: &str) -> Vec<u8> {
    let text = |text: &str| [&(text.len() as u16).to_be_bytes(), text.as_bytes()].concat();
    [vec![8], text(name), text(value)].concat()
}

fn chat_with_a_player_hover() -> Vec<u8> {
    let hover = [
        vec![10, 0, 11],
        b"hover_event".to_vec(),
        string_field("action", "show_entity"),
        string_field("id", "minecraft:player"),
        string_field("name", "Bob"),
        string_field("uuid", "00000000-0000-0000-0000-000000000001"),
        vec![0],
    ]
    .concat();
    let text = [vec![10], string_field("text", "Bob"), hover, vec![0, 0]].concat();
    packet(clientbound_v778::play_clientbound::SYSTEM_CHAT, &text)
}

fn compound(fields: Vec<(&str, NbtTag)>) -> NbtTag {
    let mut compound = NbtCompound::new();
    for (name, value) in fields {
        compound.put(name, value);
    }
    NbtTag::Compound(compound)
}

fn cursor_with_nbt() -> Vec<u8> {
    let string = |value: &str| NbtTag::String(value.to_owned());
    let item = compound(vec![
        ("Slot", NbtTag::Byte(0)),
        ("id", string("minecraft:stone")),
        ("count", NbtTag::Int(1)),
        (
            "components",
            compound(vec![
                ("minecraft:damage", NbtTag::Int(3)),
                (
                    "minecraft:custom_data",
                    compound(vec![("owner", string("somebody"))]),
                ),
            ]),
        ),
    ]);
    let chest = compound(vec![("Items", NbtTag::List(vec![item]))]);
    let entity = compound(vec![
        ("NoAI", NbtTag::Byte(1)),
        ("Health", NbtTag::Float(10.0)),
        ("Tags", NbtTag::List(vec![string("a"), string("b")])),
    ]);
    let component = |name| var_int(registry_id(778, "minecraft:data_component_type", name));
    let data = |tag: &NbtTag| {
        let mut bytes = Vec::new();
        tag.encode(&mut bytes).unwrap();
        bytes
    };
    packet(
        clientbound_v778::play_clientbound::SET_CURSOR_ITEM,
        &[
            var_int(1),
            var_int(registry_id(778, "minecraft:item", "minecraft:stick")),
            var_int(2),
            var_int(0),
            component("minecraft:block_entity_data"),
            var_int(registry_id(
                778,
                "minecraft:block_entity_type",
                "minecraft:chest",
            )),
            data(&chest),
            component("minecraft:entity_data"),
            var_int(registry_id(778, "minecraft:entity_type", "minecraft:pig")),
            data(&entity),
        ]
        .concat(),
    )
}

const HOPS: [Hop; 9] = [
    Hop::V777,
    Hop::V776,
    Hop::V775,
    Hop::V774,
    Hop::V773,
    Hop::V772,
    Hop::V771,
    Hop::V770,
    Hop::V769,
];

fn target(hop: Hop, name: &str) -> i32 {
    let names = match hop.profile().unwrap().protocol() {
        777 => clientbound_ids::PACKET_NAMES_777,
        776 => clientbound_ids::PACKET_NAMES_776,
        775 => clientbound_ids::PACKET_NAMES_775,
        774 => clientbound_ids::PACKET_NAMES_774,
        773 => clientbound_ids::PACKET_NAMES_773,
        772 => clientbound_ids::PACKET_NAMES_772,
        771 => clientbound_ids::PACKET_NAMES_771,
        770 => clientbound_ids::PACKET_NAMES_770,
        769 => clientbound_ids::PACKET_NAMES_769,
        protocol => panic!("no packet names for protocol {protocol}"),
    };
    let play = names
        .iter()
        .find(|table| table.state == ConnectionState::Game && table.side == PacketSide::Clientbound)
        .unwrap();
    row_of(play.names, name).unwrap()
}

type AllocationCase = (&'static str, Vec<u8>, &'static str);

fn specific_cases(hop: Hop) -> Vec<AllocationCase> {
    match hop {
        Hop::V777 => vec![
            (
                "player info without a display name",
                packet(
                    clientbound_v778::play_clientbound::PLAYER_INFO_UPDATE,
                    &[vec![0x10], var_int(1), vec![0; 16], var_int(5)].concat(),
                ),
                "player_info_update",
            ),
            (
                "dialog by reference",
                packet(clientbound_v778::play_clientbound::SHOW_DIALOG, &var_int(3)),
                "show_dialog",
            ),
            (
                "merchant offer with a required component",
                merchant_offer(),
                "merchant_offers",
            ),
        ],
        Hop::V776 => vec![
            (
                "explosion with a stack that gets a default patch",
                explosion("minecraft:white_cushion"),
                "explode",
            ),
            (
                "explosion with a stack without a default patch",
                explosion("minecraft:stone"),
                "explode",
            ),
        ],
        Hop::V775 => vec![(
            "award stats that the hops merge",
            award_stats(),
            "award_stats",
        )],
        Hop::V773 => vec![(
            "award stats that the hops keep in order",
            award_stats(),
            "award_stats",
        )],
        Hop::V772 => vec![
            (
                "removal of an entity that is not an NPC",
                packet(
                    clientbound_v778::play_clientbound::REMOVE_ENTITIES,
                    &[var_int(1), var_int(UNKNOWN)].concat(),
                ),
                "remove_entities",
            ),
            (
                "award stats that the hops keep in order",
                award_stats(),
                "award_stats",
            ),
        ],
        _ => Vec::new(),
    }
}

fn cases(hop: Hop) -> Vec<AllocationCase> {
    let common = vec![
        (
            "renumber only",
            packet(clientbound_v778::play_clientbound::KEEP_ALIVE, &[0; 8]),
            "keep_alive",
        ),
        (
            "block update",
            packet(
                clientbound_v778::play_clientbound::BLOCK_UPDATE,
                &[vec![0; 8], var_int(1)].concat(),
            ),
            "block_update",
        ),
        (
            "entity data",
            packet(
                clientbound_v778::play_clientbound::SET_ENTITY_DATA,
                &[var_int(ZOMBIE), vec![19, 1, 8, 20, 1, 5, 0xFF]].concat(),
            ),
            "set_entity_data",
        ),
        (
            "cooldown of an item that keeps its key",
            packet(
                clientbound_v778::play_clientbound::COOLDOWN,
                &[var_int(15), b"minecraft:stone".to_vec(), var_int(20)].concat(),
            ),
            "cooldown",
        ),
    ];
    let hovers = match hop {
        Hop::V777 | Hop::V776 | Hop::V775 | Hop::V774 | Hop::V773 => vec![
            (
                "chat with a hover that no hop changes",
                chat_with_a_player_hover(),
                "system_chat",
            ),
            (
                "stack with NBT that no hop changes",
                cursor_with_nbt(),
                "set_cursor_item",
            ),
        ],
        _ => Vec::new(),
    };
    [common, specific_cases(hop), hovers].concat()
}

#[test]
fn a_warm_chain_translates_without_allocating() {
    for hop in HOPS {
        let cases = cases(hop);
        let session = Selector::default().session(hop).unwrap();
        let mut pipeline = Pipeline::play(session);
        for (_, packet, _) in &cases {
            pipeline.pump(packet);
            pipeline.pump(packet);
        }

        let mut bodies = Vec::new();
        for (label, packet, name) in &cases {
            let before = allocations();
            pipeline.pump(packet);
            let allocated = allocations() - before;

            assert_eq!(allocated, 0, "{hop:?} {label}");
            let sent = pipeline.sent();
            let ids: Vec<_> = sent.iter().map(|(id, _)| *id).collect();
            assert_eq!(ids, [target(hop, name)], "{hop:?} {label}");
            bodies.extend(sent.into_iter().map(|(_, body)| (*label, body)));
        }
        let body = |label| {
            bodies
                .iter()
                .find(|(other, _)| *other == label)
                .map(|(_, body)| body.len())
        };
        if let (Some(patched), Some(plain)) = (
            body("explosion with a stack that gets a default patch"),
            body("explosion with a stack without a default patch"),
        ) {
            assert!(patched >= plain + 3, "{patched} {plain}");
        }
    }
}

const BIOMES: i32 = 4;
const BIOME_CELLS: u16 = 4096;
const BIOME_BITS: usize = 8;
const SECTIONS: i32 = 3;

fn registry_data(registry: &str, entries: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let string = |value: &str| [var_int(value.len() as i32), value.as_bytes().to_vec()].concat();
    let count = var_int(i32::try_from(entries.len()).unwrap());
    let entries: Vec<u8> = entries
        .iter()
        .flat_map(|(key, nbt)| [string(key), vec![1], nbt.clone()].concat())
        .collect();
    packet(
        clientbound_v778::configuration_clientbound::REGISTRY_DATA,
        &[string(registry), count, entries].concat(),
    )
}

fn int_tag(name: &str, value: i32) -> Vec<u8> {
    [
        vec![3],
        u16::try_from(name.len()).unwrap().to_be_bytes().to_vec(),
        name.as_bytes().to_vec(),
        value.to_be_bytes().to_vec(),
    ]
    .concat()
}

pub(crate) fn level_configuration() -> Vec<Vec<u8>> {
    let dimension = [
        vec![10],
        int_tag("min_y", 0),
        int_tag("height", 16 * SECTIONS),
        vec![0],
    ]
    .concat();
    let biomes: Vec<(String, Vec<u8>)> = (0..BIOMES)
        .map(|index| (format!("minecraft:biome_{index}"), vec![10, 0]))
        .collect();
    let biomes: Vec<(&str, Vec<u8>)> = biomes
        .iter()
        .map(|(key, nbt)| (key.as_str(), nbt.clone()))
        .collect();
    vec![
        registry_data(
            "minecraft:dimension_type",
            &[("minecraft:overworld", dimension)],
        ),
        registry_data("minecraft:worldgen/biome", &biomes),
        registry_data("minecraft:cat_variant", &[("minecraft:black", vec![10, 0])]),
    ]
}

fn packed(bits: usize, cells: &[u16]) -> Vec<u8> {
    cells
        .chunks(64 / bits)
        .flat_map(|word| {
            let packed = word.iter().enumerate().fold(0u64, |packed, (slot, cell)| {
                packed | (u64::from(*cell) << (slot * bits))
            });
            packed.to_be_bytes()
        })
        .collect()
}

fn mixed_biomes() -> Vec<u8> {
    let cells: Vec<u16> = (0..BIOME_CELLS).map(|cell| cell % 2).collect();
    [
        vec![BIOME_BITS as u8],
        var_int(2),
        var_int(0),
        var_int(1),
        packed(BIOME_BITS, &cells),
    ]
    .concat()
}

fn mixed_biome_chunk() -> Vec<u8> {
    mixed_biome_chunk_with(&var_int(0))
}

pub(crate) fn mixed_biome_chunk_with(block_entities: &[u8]) -> Vec<u8> {
    let indices: Vec<u16> = (0..4096u16).map(|cell| cell % 16).collect();
    let palette: Vec<u8> = (1..=16).flat_map(var_int).collect();
    let states: Vec<u16> = (0..4096u16).map(|cell| cell % 300 + 1).collect();
    let single = [vec![0, 0, 0, 0, 0], var_int(0)].concat();
    let indirect = [
        vec![0x10, 0, 0, 0, 4],
        var_int(16),
        palette,
        packed(4, &indices),
    ]
    .concat();
    let direct = [vec![0x10, 0, 0, 0, 16], packed(16, &states)].concat();
    let blocks: [Vec<u8>; SECTIONS as usize] = [single, indirect, direct];
    let section: Vec<u8> = blocks
        .into_iter()
        .flat_map(|blocks| [blocks, mixed_biomes()].concat())
        .collect();
    let heightmaps = [var_int(1), var_int(1), var_int(1), vec![0; 8]].concat();
    packet(
        clientbound_v778::play_clientbound::LEVEL_CHUNK_WITH_LIGHT,
        &[
            0i32.to_be_bytes().to_vec(),
            0i32.to_be_bytes().to_vec(),
            heightmaps,
            var_int(i32::try_from(section.len()).unwrap()),
            section,
            block_entities.to_vec(),
            vec![0; 4],
        ]
        .concat(),
    )
}

fn mixed_chunks_biomes() -> Vec<u8> {
    let biomes = mixed_biomes().repeat(SECTIONS as usize);
    packet(
        clientbound_v778::play_clientbound::CHUNKS_BIOMES,
        &[
            var_int(1),
            0i32.to_be_bytes().to_vec(),
            0i32.to_be_bytes().to_vec(),
            var_int(i32::try_from(biomes.len()).unwrap()),
            biomes,
        ]
        .concat(),
    )
}

#[test]
fn a_warm_chunk_with_a_biome_resample_translates_without_allocating() {
    let seeded = Settings::default().with_hashed_seed(-4_172_144_997_902_289_642);
    let cases = [
        (
            "chunk without a hashed seed",
            Settings::default(),
            mixed_biome_chunk(),
            clientbound_v777::play_clientbound::LEVEL_CHUNK_WITH_LIGHT,
        ),
        (
            "chunk with a hashed seed",
            seeded,
            mixed_biome_chunk(),
            clientbound_v777::play_clientbound::LEVEL_CHUNK_WITH_LIGHT,
        ),
        (
            "chunk biomes with a hashed seed",
            seeded,
            mixed_chunks_biomes(),
            clientbound_v777::play_clientbound::CHUNKS_BIOMES,
        ),
    ];
    for (name, settings, chunk, target) in cases {
        let session = Selector::from(settings).session(Hop::V777).unwrap();
        let mut pipeline = Pipeline::configured(session, &level_configuration());
        pipeline.pump(&chunk);
        pipeline.pump(&chunk);

        let before = allocations();
        pipeline.pump(&chunk);
        let allocated = allocations() - before;

        assert_eq!(allocated, 0, "{name}");
        let ids: Vec<_> = pipeline.sent().iter().map(|(id, _)| *id).collect();
        assert_eq!(ids, [target], "{name}");
    }
}

const CAT: i32 = 11;
const CAT_VARIANT: u8 = 20;

#[test]
fn a_warm_chunk_and_a_warm_cat_variant_reach_each_hop_without_allocating() {
    let serializer = layouts(778)
        .and_then(|layouts| layouts.entity_data.id(EntityDataKind::CatVariant))
        .unwrap();
    let variant = [
        var_int(CAT),
        vec![CAT_VARIANT],
        var_int(serializer),
        var_int(0),
        vec![0xFF],
    ]
    .concat();
    let cases = [
        ("level_chunk_with_light", mixed_biome_chunk()),
        (
            "set_entity_data",
            packet(
                clientbound_v778::play_clientbound::SET_ENTITY_DATA,
                &variant,
            ),
        ),
    ];
    for hop in HOPS {
        let session = Selector::default().session(hop).unwrap();
        let mut pipeline = Pipeline::configured(session, &level_configuration());
        pipeline.pump(&packet(
            clientbound_v778::play_clientbound::ADD_ENTITY,
            &spawn(CAT, EntityType::Cat),
        ));
        for (name, packet) in &cases {
            pipeline.pump(packet);
            pipeline.pump(packet);

            let before = allocations();
            pipeline.pump(packet);
            let allocated = allocations() - before;

            assert_eq!(allocated, 0, "{hop:?} {name}");
            let ids: Vec<_> = pipeline.sent().iter().map(|(id, _)| *id).collect();
            assert_eq!(ids, [target(hop, name)], "{hop:?} {name}");
        }
    }
}

#[test]
fn a_warm_inbound_packet_translates_without_allocating() {
    let click = [
        var_int(3),
        var_int(41),
        vec![0, 5, 1],
        var_int(0),
        var_int(0),
        vec![0],
    ]
    .concat();
    let cases = [
        (
            "rewrite",
            serverbound_v776::play_serverbound::CONTAINER_CLICK,
            click,
            serverbound_v778::play_serverbound::CONTAINER_CLICK,
        ),
        (
            "swing",
            serverbound_v776::play_serverbound::SWING,
            vec![0],
            serverbound_v778::play_serverbound::PUNCH,
        ),
    ];
    for (name, id, body, target) in cases {
        let mut session = Selector::default().session(Hop::V776).unwrap();
        session.shared.phase = Phase::Game;
        let frame = PacketFrame {
            id,
            body: Bytes::from(body),
        };
        let mut buffers = TranslationBuffers::default();
        let mut out = Vec::new();
        for _ in 0..2 {
            out.clear();
            up(&mut session, &frame, &mut out, &mut buffers).unwrap();
        }

        out.clear();
        let before = allocations();
        up(&mut session, &frame, &mut out, &mut buffers).unwrap();
        let allocated = allocations() - before;

        assert_eq!(allocated, 0, "{name}");
        let ids: Vec<_> = out.iter().map(|frame| frame.id).collect();
        assert_eq!(ids, [target], "{name}");
    }
}

#[test]
fn the_buffers_state_the_memory_that_a_chunk_takes() {
    assert_eq!(TranslationBuffers::default().capacity(), 0);
    let session = Selector::default().session(Hop::V777).unwrap();
    let mut pipeline = Pipeline::configured(session, &level_configuration());
    pipeline.pump(&mixed_biome_chunk());
    let [(_, chunk)] = &pipeline.sent()[..] else {
        panic!("one chunk");
    };
    assert!(pipeline.buffers.capacity() >= chunk.len());
}
