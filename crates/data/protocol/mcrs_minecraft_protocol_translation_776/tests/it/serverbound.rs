use mcrs_minecraft_protocol::record_packets;
use mcrs_minecraft_protocol::{ConnectionState, PacketSide};
use mcrs_minecraft_protocol_layout::Layouts;
use mcrs_minecraft_protocol_layout::layouts;
use std::collections::BTreeMap;

use mcrs_minecraft_protocol::frame::Translated;
use mcrs_minecraft_protocol::{Decode, Encode, VarInt};
use mcrs_minecraft_protocol_layout::Walker;
use mcrs_minecraft_protocol_serverbound::packet_ids::v776 as serverbound_v776;
use mcrs_minecraft_protocol_serverbound::packet_ids::v777 as serverbound_v777;
use mcrs_minecraft_protocol_translation::Hop;
use mcrs_minecraft_protocol_translation_776::State;
use mcrs_minecraft_protocol_translation_core::Edits;
use mcrs_minecraft_protocol_translation_core::{
    Counters, Frame, HopContext, Malformed, Phase, Records, SessionState, Settings, TranslateError,
};

use crate::driver::{Packet, hop_up, id, lengthed, unlengthed};
use mcrs_minecraft_item_shape::SHAPES_776;

const MAGIC: &[u8] = b"MCRSCAP\x01";
const SERVERBOUND: u8 = 0;
const PLAY: u8 = 4;
const HEADER: usize = 18;

fn var_int(value: i32) -> Vec<u8> {
    let mut out = Vec::new();
    VarInt(value).encode(&mut out).unwrap();
    out
}

fn string(value: &str) -> Vec<u8> {
    [
        var_int(i32::try_from(value.len()).unwrap()),
        value.as_bytes().to_vec(),
    ]
    .concat()
}

struct Inbound {
    hop: HopContext,
    state: SessionState,
    local: State,
}

impl Inbound {
    fn new() -> Self {
        let session = Hop::V776.session(Settings::default()).unwrap();
        let mut state = session.shared;
        state.phase = Phase::Game;
        Self {
            hop: session.hops[1],
            state,
            local: State::default(),
        }
    }

    fn send(&mut self, id: i32, body: &[u8]) -> Result<Vec<Packet>, TranslateError> {
        let hop = self.hop;
        let creative = id == serverbound_v776::play_serverbound::SET_CREATIVE_MODE_SLOT;
        let sent = if creative {
            lengthed(&SHAPES_776, body)
        } else {
            body.to_vec()
        };
        let body = sent.as_slice();
        let mut buf = Vec::new();
        let translated = hop_up(
            &hop,
            &mut self.state,
            &mut self.local,
            Phase::Game,
            Frame { id, body },
            Records {
                buf: &mut buf,
                edits: &mut Edits::default(),
            },
            &mut Vec::new(),
        )?;
        if translated == Translated::Unchanged {
            let renumbered = hop.plans.up(Phase::Game).unwrap().renumber(id)?;
            let body = if creative {
                unlengthed(body)
            } else {
                body.to_vec()
            };
            return Ok(vec![(renumbered, body)]);
        }
        let mut packets = Vec::new();
        for packet in record_packets(&buf) {
            let mut packet = packet.unwrap();
            let id = VarInt::decode(&mut packet).unwrap().0;
            let body =
                if creative && id == serverbound_v777::play_serverbound::SET_CREATIVE_MODE_SLOT {
                    unlengthed(packet)
                } else {
                    packet.to_vec()
                };
            packets.push((id, body));
        }
        Ok(packets)
    }

    fn dropped(&self) -> u64 {
        self.state.counters.dropped
    }

    fn pruned(&self) -> u64 {
        self.state.counters.pruned
    }
}

fn malformed() -> Result<Vec<Packet>, TranslateError> {
    Err(TranslateError::Malformed(Malformed::Body))
}

fn names(protocol: i32) -> Vec<String> {
    let path = format!(
        "{}/assets/mcrs/protocol_translation/{protocol}/packets.json",
        std::fs::canonicalize("../../../..").unwrap().display()
    );
    let tables: BTreeMap<String, Vec<String>> =
        serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    tables["play/serverbound"].clone()
}

fn be(bytes: &[u8]) -> usize {
    bytes
        .iter()
        .fold(0, |value, byte| value << 8 | usize::from(*byte))
}

#[test]
fn every_serverbound_record_of_the_capture_translates_and_decodes() {
    let bytes = std::fs::read(std::path::Path::new("tests/fixtures/776.cap")).unwrap();
    let (older, newer) = (names(776), names(777));
    let mut inbound = Inbound::new();
    let mut walker = Walker::new(layouts_777().stacks, |_| {});
    let mut rest = bytes.strip_prefix(MAGIC).unwrap();
    let (mut seen, mut merged, mut waiting) = (0, 0, false);
    while !rest.is_empty() {
        let (head, tail) = rest.split_at(HEADER);
        let (packet, tail) = tail.split_at(be(&head[14..18]));
        rest = tail;
        assert_eq!(head[8], SERVERBOUND);
        if head[9] != PLAY {
            continue;
        }
        let mut body = packet;
        let id = VarInt::decode(&mut body).unwrap().0;
        let out = inbound.send(id, body).unwrap();
        seen += 1;
        merged += usize::from(out.is_empty());
        let after_accept = std::mem::replace(
            &mut waiting,
            id == serverbound_v776::play_serverbound::ACCEPT_TELEPORTATION,
        );
        let mut name = &older[usize::try_from(id).unwrap()];
        for (target, translated) in &out {
            let layout =
                layouts_777().packet(ConnectionState::Game, PacketSide::Serverbound, *target);
            let target = &newer[usize::try_from(*target).unwrap()];
            if after_accept {
                assert_eq!(target, "minecraft:accept_teleportation");
                name = target;
            }
            assert_eq!(target, name);
            match layout {
                Some(layout) => walker.body(&layout.layout, translated).unwrap(),
                None => assert_eq!(translated, body, "{name}"),
            }
        }
    }
    assert_eq!(seen, 280);
    assert_eq!(merged, 1, "one accept_teleportation waits for its move");
    assert_eq!(inbound.dropped(), 0);
}

#[test]
fn an_accept_with_no_known_destination_takes_the_position_of_the_answer() {
    let placement = [vec![1; 24], vec![2; 4], vec![3; 4]].concat();
    let body = [placement.clone(), vec![1]].concat();
    let mut inbound = Inbound::new();
    assert_eq!(
        inbound.send(
            serverbound_v776::play_serverbound::ACCEPT_TELEPORTATION,
            &var_int(300)
        ),
        Ok(vec![])
    );
    assert_eq!(
        inbound.send(
            serverbound_v776::play_serverbound::MOVE_PLAYER_POS_ROT,
            &body
        ),
        Ok(vec![(
            serverbound_v777::play_serverbound::ACCEPT_TELEPORTATION,
            [var_int(300), placement].concat()
        )])
    );
    assert_eq!(
        inbound.send(
            serverbound_v776::play_serverbound::MOVE_PLAYER_POS_ROT,
            &body
        ),
        Ok(vec![(
            serverbound_v777::play_serverbound::MOVE_PLAYER_POS_ROT,
            body
        )])
    );
}

#[test]
fn a_held_accept_waits_for_one_answer_to_each_accept() {
    let position = vec![4; 24];
    let between = [
        (
            serverbound_v776::play_serverbound::PONG,
            serverbound_v777::play_serverbound::PONG,
            vec![0, 0, 0, 7],
        ),
        (
            serverbound_v776::play_serverbound::CHUNK_BATCH_RECEIVED,
            serverbound_v777::play_serverbound::CHUNK_BATCH_RECEIVED,
            20.0f32.to_be_bytes().to_vec(),
        ),
        (
            serverbound_v776::play_serverbound::KEEP_ALIVE,
            serverbound_v777::play_serverbound::KEEP_ALIVE,
            vec![5; 8],
        ),
        (
            serverbound_v776::play_serverbound::MOVE_PLAYER_POS,
            serverbound_v777::play_serverbound::MOVE_PLAYER_POS,
            [position, vec![1]].concat(),
        ),
        (
            serverbound_v776::play_serverbound::MOVE_PLAYER_STATUS_ONLY,
            serverbound_v777::play_serverbound::MOVE_PLAYER_STATUS_ONLY,
            vec![1],
        ),
    ];
    let placement = vec![1; 32];
    let mut inbound = Inbound::new();
    for teleport in [300, 301] {
        assert_eq!(
            inbound.send(
                serverbound_v776::play_serverbound::ACCEPT_TELEPORTATION,
                &var_int(teleport)
            ),
            Ok(vec![])
        );
        for (id, native, body) in &between {
            assert_eq!(
                inbound.send(*id, body),
                Ok(vec![(*native, body.clone())]),
                "packet {id} after the accept of {teleport}"
            );
        }
    }
    assert_eq!(
        inbound.send(
            serverbound_v776::play_serverbound::MOVE_PLAYER_POS_ROT,
            &[2; 33]
        ),
        Ok(vec![]),
        "the answer to the replaced accept"
    );
    assert_eq!(
        inbound.send(
            serverbound_v776::play_serverbound::MOVE_PLAYER_POS_ROT,
            &[placement.clone(), vec![1]].concat()
        ),
        Ok(vec![(
            serverbound_v777::play_serverbound::ACCEPT_TELEPORTATION,
            [var_int(301), placement].concat()
        )]),
        "the newest accept takes the last answer"
    );
    assert_eq!(inbound.dropped(), 1, "the replaced accept");

    let tick_end = serverbound_v776::play_serverbound::CLIENT_TICK_END;
    inbound
        .send(
            serverbound_v776::play_serverbound::ACCEPT_TELEPORTATION,
            &var_int(302),
        )
        .unwrap();
    assert_eq!(
        inbound.send(tick_end, &[]),
        Ok(vec![(
            serverbound_v777::play_serverbound::CLIENT_TICK_END,
            vec![]
        )]),
        "an accept with no answer and no known destination ends with the tick"
    );
    assert_eq!(inbound.dropped(), 2);
}

#[test]
fn a_swing_becomes_a_punch_except_after_a_use_or_a_drop() {
    let swing = |inbound: &mut Inbound, hand: i32| {
        inbound.send(serverbound_v776::play_serverbound::SWING, &var_int(hand))
    };
    let punch = Ok(vec![(serverbound_v777::play_serverbound::PUNCH, vec![])]);
    let action = |action: i32| [var_int(action), vec![0; 8], vec![1], var_int(5)].concat();
    let uses: [(i32, Vec<u8>); 4] = [
        (serverbound_v776::play_serverbound::USE_ITEM_ON, vec![]),
        (serverbound_v776::play_serverbound::USE_ITEM, vec![]),
        (serverbound_v776::play_serverbound::PLAYER_ACTION, action(4)),
        (serverbound_v776::play_serverbound::PLAYER_ACTION, action(3)),
    ];

    let mut inbound = Inbound::new();
    assert_eq!(swing(&mut inbound, 0), punch);
    assert_eq!(swing(&mut inbound, 1), Ok(vec![]));
    assert_eq!(inbound.state.counters, Counters::default());

    for (id, body) in uses {
        let mut inbound = Inbound::new();
        inbound.send(id, &body).unwrap();
        for _ in 0..2 {
            assert_eq!(swing(&mut inbound, 0), Ok(vec![]), "{id}");
            inbound
                .send(serverbound_v776::play_serverbound::CLIENT_TICK_END, &[])
                .unwrap();
        }
        assert_eq!(swing(&mut inbound, 0), Ok(vec![]), "{id} in the third tick");
        inbound
            .send(serverbound_v776::play_serverbound::CLIENT_TICK_END, &[])
            .unwrap();
        assert_eq!(swing(&mut inbound, 0), punch, "{id} after the window");
        assert_eq!(inbound.state.counters, Counters::default(), "{id}");
    }
    let mut inbound = Inbound::new();
    inbound
        .send(
            serverbound_v776::play_serverbound::PLAYER_ACTION,
            &action(2),
        )
        .unwrap();
    assert_eq!(swing(&mut inbound, 0), punch, "a dig is not a use");
    assert_eq!(swing(&mut inbound, 2), malformed());
}

#[test]
fn player_actions_after_the_first_move_up_by_one() {
    let tail = [vec![0; 8], vec![1], var_int(5)].concat();
    for (from, to) in [(0, 0), (1, 2), (2, 3), (3, 4), (4, 5), (5, 6), (6, 7)] {
        let body = [var_int(from), tail.clone()].concat();
        assert_eq!(
            Inbound::new().send(serverbound_v776::play_serverbound::PLAYER_ACTION, &body),
            Ok(vec![(
                serverbound_v777::play_serverbound::PLAYER_ACTION,
                [var_int(to), tail.clone()].concat()
            )]),
            "action {from}"
        );
    }
    let body = [var_int(7), tail].concat();
    assert_eq!(
        Inbound::new().send(serverbound_v776::play_serverbound::PLAYER_ACTION, &body),
        malformed()
    );
}

#[test]
fn a_sign_update_moves_the_front_flag_to_a_trailing_side() {
    let lines = ["a", "", "ccc", "d"].map(string).concat();
    for (front, side) in [(0, 0), (1, 1)] {
        let body = [vec![7; 8], vec![front], lines.clone()].concat();
        assert_eq!(
            Inbound::new().send(serverbound_v776::play_serverbound::SIGN_UPDATE, &body),
            Ok(vec![(
                serverbound_v777::play_serverbound::SIGN_UPDATE,
                [vec![7; 8], lines.clone(), var_int(side)].concat()
            )])
        );
    }
    let short = [vec![7; 8], vec![1], string("a")].concat();
    assert_eq!(
        Inbound::new().send(serverbound_v776::play_serverbound::SIGN_UPDATE, &short),
        malformed()
    );
}

fn claim(item: i32, adds: &[(i32, i32)], removes: &[i32]) -> Vec<u8> {
    let mut out = vec![1];
    out.extend(var_int(item));
    out.extend(var_int(2));
    out.extend(var_int(i32::try_from(adds.len()).unwrap()));
    for (component, hash) in adds {
        out.extend(var_int(*component));
        out.extend(hash.to_be_bytes());
    }
    out.extend(var_int(i32::try_from(removes.len()).unwrap()));
    for component in removes {
        out.extend(var_int(*component));
    }
    out
}

fn click(carried: &[u8]) -> Vec<u8> {
    [
        var_int(3),
        var_int(41),
        vec![0, 5, 1],
        var_int(0),
        var_int(0),
        carried.to_vec(),
    ]
    .concat()
}

fn item_id(protocol: i32, key: &str) -> i32 {
    id(protocol, "minecraft:item", &format!("minecraft:{key}"))
}

fn component_id(protocol: i32, key: &str) -> i32 {
    id(
        protocol,
        "minecraft:data_component_type",
        &format!("minecraft:{key}"),
    )
}

fn never_matching(item: i32) -> Vec<u8> {
    [vec![1], var_int(item), var_int(0), var_int(0), var_int(0)].concat()
}

#[test]
fn claims_map_by_key_and_unsafe_types_never_match() {
    let (apple, native_apple) = (item_id(776, "apple"), item_id(777, "apple"));
    let lore = (component_id(776, "lore"), component_id(777, "lore"));
    let swing = (
        component_id(776, "swing_animation"),
        component_id(777, "attack_animation"),
    );
    let never = never_matching(native_apple);
    let cases = [
        (
            claim(apple, &[(lore.0, 9)], &[]),
            claim(native_apple, &[(lore.1, 9)], &[]),
            0,
        ),
        (
            claim(apple, &[(swing.0, 4)], &[swing.0]),
            claim(native_apple, &[(swing.1, 4)], &[swing.1]),
            0,
        ),
        (
            claim(apple, &[(component_id(776, "map_color"), 4)], &[]),
            never.clone(),
            1,
        ),
        (
            claim(apple, &[], &[component_id(776, "map_color")]),
            never.clone(),
            1,
        ),
        (
            claim(apple, &[(component_id(776, "trim"), 4)], &[]),
            never.clone(),
            1,
        ),
        (
            claim(
                apple,
                &[(component_id(776, "provides_trim_material"), 4)],
                &[],
            ),
            never.clone(),
            1,
        ),
        (
            claim(apple, &[(component_id(776, "instrument"), 4)], &[]),
            never.clone(),
            1,
        ),
        (
            claim(apple, &[], &[component_id(776, "trim")]),
            claim(native_apple, &[], &[component_id(777, "trim")]),
            0,
        ),
        (
            claim(apple, &[(component_id(776, "block_entity_data"), 4)], &[]),
            never.clone(),
            1,
        ),
        (
            claim(apple, &[(component_id(776, "entity_data"), 4)], &[]),
            never.clone(),
            1,
        ),
        (
            claim(apple, &[(component_id(776, "bucket_entity_data"), 4)], &[]),
            never.clone(),
            1,
        ),
        (
            claim(apple, &[], &[component_id(776, "bucket_entity_data")]),
            claim(
                native_apple,
                &[],
                &[component_id(777, "bucket_entity_data")],
            ),
            0,
        ),
    ];
    for (carried, expected, resynced) in cases {
        let mut inbound = Inbound::new();
        assert_eq!(
            inbound.send(
                serverbound_v776::play_serverbound::CONTAINER_CLICK,
                &click(&carried)
            ),
            Ok(vec![(
                serverbound_v777::play_serverbound::CONTAINER_CLICK,
                click(&expected)
            )])
        );
        assert_eq!(inbound.state.counters.resynced, resynced);
    }
    assert!(
        Inbound::new()
            .send(
                serverbound_v776::play_serverbound::CONTAINER_CLICK,
                &click(&claim(apple, &[(500, 1)], &[]))
            )
            .is_err(),
        "an id outside the registry is refused"
    );
}

#[test]
fn a_creative_stack_maps_its_item_and_rewrites_its_patch() {
    let apple = |protocol| id(protocol, "minecraft:item", "minecraft:apple");
    let slot = vec![0, 36];
    let stack =
        |item: i32, adds: i32| [var_int(5), var_int(item), var_int(adds), var_int(0)].concat();
    assert_eq!(
        Inbound::new().send(
            serverbound_v776::play_serverbound::SET_CREATIVE_MODE_SLOT,
            &[slot.clone(), stack(apple(776), 0)].concat()
        ),
        Ok(vec![(
            serverbound_v777::play_serverbound::SET_CREATIVE_MODE_SLOT,
            [slot.clone(), stack(apple(777), 0)].concat()
        )])
    );
    let mut inbound = Inbound::new();
    let map_color = [var_int(45), vec![0, 1, 2, 3]].concat();
    assert_eq!(
        inbound.send(
            serverbound_v776::play_serverbound::SET_CREATIVE_MODE_SLOT,
            &[slot.clone(), stack(apple(776), 1), map_color].concat()
        ),
        Ok(vec![(
            serverbound_v777::play_serverbound::SET_CREATIVE_MODE_SLOT,
            [slot.clone(), stack(apple(777), 0)].concat()
        )])
    );
    assert_eq!((inbound.dropped(), inbound.pruned()), (0, 1));
    assert_eq!(
        Inbound::new().send(
            serverbound_v776::play_serverbound::SET_CREATIVE_MODE_SLOT,
            &[slot.clone(), var_int(0)].concat()
        ),
        Ok(vec![(
            serverbound_v777::play_serverbound::SET_CREATIVE_MODE_SLOT,
            [slot, var_int(0)].concat()
        )])
    );
}

fn layouts_777() -> &'static Layouts {
    layouts(777).unwrap()
}
