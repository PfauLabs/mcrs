use mcrs_minecraft_protocol::bytes::Bytes;
use mcrs_minecraft_protocol::frame::PacketFrame;
use mcrs_minecraft_protocol_clientbound::packet_ids::v772 as clientbound_v772;
use mcrs_minecraft_protocol_clientbound::packet_ids::v773 as clientbound_v773;
use mcrs_minecraft_protocol_clientbound::packet_ids::v774 as clientbound_v774;
use mcrs_minecraft_protocol_clientbound::packet_ids::v775 as clientbound_v775;
use mcrs_minecraft_protocol_clientbound::packet_ids::v776 as clientbound_v776;
use mcrs_minecraft_protocol_clientbound::packet_ids::v777 as clientbound_v777;
use mcrs_minecraft_protocol_clientbound::packet_ids::v778 as clientbound_v778;
use mcrs_minecraft_protocol_serverbound::packet_ids::v776 as serverbound_v776;
use mcrs_minecraft_protocol_serverbound::packet_ids::v778 as serverbound_v778;
use mcrs_minecraft_protocol_translation::{Hop, up};
use mcrs_minecraft_protocol_translation_core::{Phase, Settings};
use mcrs_test_alloc::allocations;

use crate::pipeline::{Pipeline, ZOMBIE, packet, registry_id, var_int};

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

struct Targets {
    keep_alive: i32,
    block_update: i32,
    entity_data: i32,
}

fn plain(targets: Targets) -> Vec<(&'static str, Vec<u8>, i32)> {
    vec![
        (
            "renumber only",
            packet(clientbound_v778::play_clientbound::KEEP_ALIVE, &[0; 8]),
            targets.keep_alive,
        ),
        (
            "block update",
            packet(
                clientbound_v778::play_clientbound::BLOCK_UPDATE,
                &[vec![0; 8], var_int(1)].concat(),
            ),
            targets.block_update,
        ),
        (
            "entity data",
            packet(
                clientbound_v778::play_clientbound::SET_ENTITY_DATA,
                &[var_int(ZOMBIE), vec![19, 1, 8, 20, 1, 5, 0xFF]].concat(),
            ),
            targets.entity_data,
        ),
    ]
}

#[test]
fn a_warm_chain_translates_without_allocating() {
    let hops = [
        (
            Hop::V777,
            vec![
                (
                    "renumber only",
                    packet(clientbound_v778::play_clientbound::KEEP_ALIVE, &[0; 8]),
                    clientbound_v777::play_clientbound::KEEP_ALIVE,
                ),
                (
                    "block update",
                    packet(
                        clientbound_v778::play_clientbound::BLOCK_UPDATE,
                        &[vec![0; 8], var_int(1)].concat(),
                    ),
                    clientbound_v777::play_clientbound::BLOCK_UPDATE,
                ),
                (
                    "entity data",
                    packet(
                        clientbound_v778::play_clientbound::SET_ENTITY_DATA,
                        &[var_int(ZOMBIE), vec![19, 1, 8, 20, 1, 5, 0xFF]].concat(),
                    ),
                    clientbound_v777::play_clientbound::SET_ENTITY_DATA,
                ),
                (
                    "player info without a display name",
                    packet(
                        clientbound_v778::play_clientbound::PLAYER_INFO_UPDATE,
                        &[vec![0x10], var_int(1), vec![0; 16], var_int(5)].concat(),
                    ),
                    clientbound_v777::play_clientbound::PLAYER_INFO_UPDATE,
                ),
                (
                    "dialog by reference",
                    packet(clientbound_v778::play_clientbound::SHOW_DIALOG, &var_int(3)),
                    clientbound_v777::play_clientbound::SHOW_DIALOG,
                ),
                (
                    "merchant offer with a required component",
                    merchant_offer(),
                    clientbound_v777::play_clientbound::MERCHANT_OFFERS,
                ),
            ],
        ),
        (
            Hop::V776,
            vec![
                (
                    "renumber only",
                    packet(clientbound_v778::play_clientbound::KEEP_ALIVE, &[0; 8]),
                    clientbound_v776::play_clientbound::KEEP_ALIVE,
                ),
                (
                    "explosion with a stack that gets a default patch",
                    explosion("minecraft:white_cushion"),
                    clientbound_v776::play_clientbound::EXPLODE,
                ),
                (
                    "explosion with a stack without a default patch",
                    explosion("minecraft:stone"),
                    clientbound_v776::play_clientbound::EXPLODE,
                ),
            ],
        ),
        (
            Hop::V775,
            [
                plain(Targets {
                    keep_alive: clientbound_v775::play_clientbound::KEEP_ALIVE,
                    block_update: clientbound_v775::play_clientbound::BLOCK_UPDATE,
                    entity_data: clientbound_v775::play_clientbound::SET_ENTITY_DATA,
                }),
                vec![(
                    "award stats that the hops merge",
                    award_stats(),
                    clientbound_v775::play_clientbound::AWARD_STATS,
                )],
            ]
            .concat(),
        ),
        (
            Hop::V774,
            plain(Targets {
                keep_alive: clientbound_v774::play_clientbound::KEEP_ALIVE,
                block_update: clientbound_v774::play_clientbound::BLOCK_UPDATE,
                entity_data: clientbound_v774::play_clientbound::SET_ENTITY_DATA,
            }),
        ),
        (
            Hop::V773,
            [
                plain(Targets {
                    keep_alive: clientbound_v773::play_clientbound::KEEP_ALIVE,
                    block_update: clientbound_v773::play_clientbound::BLOCK_UPDATE,
                    entity_data: clientbound_v773::play_clientbound::SET_ENTITY_DATA,
                }),
                vec![(
                    "award stats that the hops keep in order",
                    award_stats(),
                    clientbound_v773::play_clientbound::AWARD_STATS,
                )],
            ]
            .concat(),
        ),
        (
            Hop::V772,
            [
                plain(Targets {
                    keep_alive: clientbound_v772::play_clientbound::KEEP_ALIVE,
                    block_update: clientbound_v772::play_clientbound::BLOCK_UPDATE,
                    entity_data: clientbound_v772::play_clientbound::SET_ENTITY_DATA,
                }),
                vec![
                    (
                        "removal of an entity that is not an NPC",
                        packet(
                            clientbound_v778::play_clientbound::REMOVE_ENTITIES,
                            &[var_int(1), var_int(UNKNOWN)].concat(),
                        ),
                        clientbound_v772::play_clientbound::REMOVE_ENTITIES,
                    ),
                    (
                        "award stats that the hops keep in order",
                        award_stats(),
                        clientbound_v772::play_clientbound::AWARD_STATS,
                    ),
                ],
            ]
            .concat(),
        ),
    ];
    for (hop, cases) in hops {
        let session = hop.session(Settings::default()).unwrap();
        let mut pipeline = Pipeline::play(hop.route(), session);
        for (_, packet, _) in &cases {
            pipeline.pump(packet);
            pipeline.pump(packet);
        }

        let mut bodies = Vec::new();
        for (name, packet, target) in &cases {
            let before = allocations();
            pipeline.pump(packet);
            let allocated = allocations() - before;

            assert_eq!(allocated, 0, "{hop:?} {name}");
            let sent = pipeline.sent();
            let ids: Vec<_> = sent.iter().map(|(id, _)| *id).collect();
            assert_eq!(ids, [*target], "{hop:?} {name}");
            bodies.extend(sent.into_iter().map(|(_, body)| (*name, body)));
        }
        let body = |name| {
            bodies
                .iter()
                .find(|(other, _)| *other == name)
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
const BIOME_CELLS: usize = 4096;
const BIOME_BITS: usize = 8;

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

fn level_configuration() -> Vec<Vec<u8>> {
    let dimension = [
        vec![10],
        int_tag("min_y", 0),
        int_tag("height", 16),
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
    ]
}

fn mixed_biomes() -> Vec<u8> {
    let per_long = 64 / BIOME_BITS;
    let words: Vec<u8> = (0..BIOME_CELLS / per_long)
        .flat_map(|word| {
            let packed = (0..per_long).fold(0u64, |packed, slot| {
                let cell = word * per_long + slot;
                packed | (((cell & 1) as u64) << (slot * BIOME_BITS))
            });
            packed.to_be_bytes()
        })
        .collect();
    [
        vec![BIOME_BITS as u8],
        var_int(2),
        var_int(0),
        var_int(1),
        words,
    ]
    .concat()
}

fn mixed_biome_chunk() -> Vec<u8> {
    let section = [vec![0, 0, 0, 0, 0], var_int(0), mixed_biomes()].concat();
    packet(
        clientbound_v778::play_clientbound::LEVEL_CHUNK_WITH_LIGHT,
        &[
            0i32.to_be_bytes().to_vec(),
            0i32.to_be_bytes().to_vec(),
            var_int(0),
            var_int(i32::try_from(section.len()).unwrap()),
            section,
            var_int(0),
            vec![0; 4],
        ]
        .concat(),
    )
}

fn mixed_chunks_biomes() -> Vec<u8> {
    let biomes = mixed_biomes();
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
        let session = Hop::V777.session(settings).unwrap();
        let mut pipeline = Pipeline::configured(Hop::V777.route(), session, &level_configuration());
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

#[test]
fn a_warm_inbound_rewrite_translates_without_allocating() {
    let route = Hop::V776.route();
    let mut session = Hop::V776.session(Settings::default()).unwrap();
    session.shared.phase = Phase::Game;
    let click = PacketFrame {
        id: serverbound_v776::play_serverbound::CONTAINER_CLICK,
        body: Bytes::from(
            [
                var_int(3),
                var_int(41),
                vec![0, 5, 1],
                var_int(0),
                var_int(0),
                vec![0],
            ]
            .concat(),
        ),
    };
    let mut out = Vec::new();
    for _ in 0..2 {
        out.clear();
        up(route, &mut session, &click, &mut out).unwrap();
    }

    out.clear();
    let before = allocations();
    up(route, &mut session, &click, &mut out).unwrap();
    let allocated = allocations() - before;

    assert_eq!(allocated, 0);
    let ids: Vec<_> = out.iter().map(|frame| frame.id).collect();
    assert_eq!(ids, [serverbound_v778::play_serverbound::CONTAINER_CLICK]);
}

#[test]
fn a_warm_inbound_swing_translates_without_allocating() {
    let route = Hop::V776.route();
    let mut session = Hop::V776.session(Settings::default()).unwrap();
    session.shared.phase = Phase::Game;
    let swing = PacketFrame {
        id: serverbound_v776::play_serverbound::SWING,
        body: Bytes::from_static(&[0]),
    };
    let mut out = Vec::new();
    for _ in 0..2 {
        out.clear();
        up(route, &mut session, &swing, &mut out).unwrap();
    }

    out.clear();
    let before = allocations();
    up(route, &mut session, &swing, &mut out).unwrap();
    let allocated = allocations() - before;

    assert_eq!(allocated, 0);
    let ids: Vec<_> = out.iter().map(|frame| frame.id).collect();
    assert_eq!(ids, [serverbound_v778::play_serverbound::PUNCH]);
}
