use mcrs_minecraft_protocol::bytes::Bytes;
use mcrs_minecraft_protocol::frame::PacketFrame;
use mcrs_minecraft_protocol_translation::{Hop, up};
use mcrs_minecraft_protocol_translation_core::ids::{v772, v773, v774, v775, v776, v777, v778};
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
        v778::play_clientbound::EXPLODE,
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

struct Targets {
    keep_alive: i32,
    block_update: i32,
    entity_data: i32,
}

fn plain(targets: Targets) -> Vec<(&'static str, Vec<u8>, i32)> {
    vec![
        (
            "renumber only",
            packet(v778::play_clientbound::KEEP_ALIVE, &[0; 8]),
            targets.keep_alive,
        ),
        (
            "block update",
            packet(
                v778::play_clientbound::BLOCK_UPDATE,
                &[vec![0; 8], var_int(1)].concat(),
            ),
            targets.block_update,
        ),
        (
            "entity data",
            packet(
                v778::play_clientbound::SET_ENTITY_DATA,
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
                    packet(v778::play_clientbound::KEEP_ALIVE, &[0; 8]),
                    v777::play_clientbound::KEEP_ALIVE,
                ),
                (
                    "block update",
                    packet(
                        v778::play_clientbound::BLOCK_UPDATE,
                        &[vec![0; 8], var_int(1)].concat(),
                    ),
                    v777::play_clientbound::BLOCK_UPDATE,
                ),
                (
                    "entity data",
                    packet(
                        v778::play_clientbound::SET_ENTITY_DATA,
                        &[var_int(ZOMBIE), vec![19, 1, 8, 20, 1, 5, 0xFF]].concat(),
                    ),
                    v777::play_clientbound::SET_ENTITY_DATA,
                ),
                (
                    "player info without a display name",
                    packet(
                        v778::play_clientbound::PLAYER_INFO_UPDATE,
                        &[vec![0x10], var_int(1), vec![0; 16], var_int(5)].concat(),
                    ),
                    v777::play_clientbound::PLAYER_INFO_UPDATE,
                ),
                (
                    "dialog by reference",
                    packet(v778::play_clientbound::SHOW_DIALOG, &var_int(3)),
                    v777::play_clientbound::SHOW_DIALOG,
                ),
            ],
        ),
        (
            Hop::V776,
            vec![
                (
                    "renumber only",
                    packet(v778::play_clientbound::KEEP_ALIVE, &[0; 8]),
                    v776::play_clientbound::KEEP_ALIVE,
                ),
                (
                    "explosion with a stack that gets a default patch",
                    explosion("minecraft:white_cushion"),
                    v776::play_clientbound::EXPLODE,
                ),
                (
                    "explosion with a stack without a default patch",
                    explosion("minecraft:stone"),
                    v776::play_clientbound::EXPLODE,
                ),
            ],
        ),
        (
            Hop::V775,
            plain(Targets {
                keep_alive: v775::play_clientbound::KEEP_ALIVE,
                block_update: v775::play_clientbound::BLOCK_UPDATE,
                entity_data: v775::play_clientbound::SET_ENTITY_DATA,
            }),
        ),
        (
            Hop::V774,
            plain(Targets {
                keep_alive: v774::play_clientbound::KEEP_ALIVE,
                block_update: v774::play_clientbound::BLOCK_UPDATE,
                entity_data: v774::play_clientbound::SET_ENTITY_DATA,
            }),
        ),
        (
            Hop::V773,
            plain(Targets {
                keep_alive: v773::play_clientbound::KEEP_ALIVE,
                block_update: v773::play_clientbound::BLOCK_UPDATE,
                entity_data: v773::play_clientbound::SET_ENTITY_DATA,
            }),
        ),
        (
            Hop::V772,
            [
                plain(Targets {
                    keep_alive: v772::play_clientbound::KEEP_ALIVE,
                    block_update: v772::play_clientbound::BLOCK_UPDATE,
                    entity_data: v772::play_clientbound::SET_ENTITY_DATA,
                }),
                vec![(
                    "removal of an entity that is not an NPC",
                    packet(
                        v778::play_clientbound::REMOVE_ENTITIES,
                        &[var_int(1), var_int(UNKNOWN)].concat(),
                    ),
                    v772::play_clientbound::REMOVE_ENTITIES,
                )],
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

#[test]
fn a_warm_inbound_rewrite_translates_without_allocating() {
    let route = Hop::V776.route();
    let mut session = Hop::V776.session(Settings::default()).unwrap();
    session.phase = Phase::Game;
    let click = PacketFrame {
        id: v776::play_serverbound::CONTAINER_CLICK,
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
    assert_eq!(ids, [v778::play_serverbound::CONTAINER_CLICK]);
}

#[test]
fn a_warm_inbound_swing_translates_without_allocating() {
    let route = Hop::V776.route();
    let mut session = Hop::V776.session(Settings::default()).unwrap();
    session.phase = Phase::Game;
    let swing = PacketFrame {
        id: v776::play_serverbound::SWING,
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
    assert_eq!(ids, [v778::play_serverbound::PUNCH]);
}
