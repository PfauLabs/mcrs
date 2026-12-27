use glam::DVec3;
use mcrs_minecraft_core::{Look, RelativeFlags};
use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol::record_packets;
use mcrs_minecraft_protocol::{ConnectionState, PacketSide};
use mcrs_minecraft_protocol_layout::Layouts;
use mcrs_minecraft_protocol_layout::layouts;
use mcrs_test_alloc::process_totals;
use std::collections::BTreeMap;

use mcrs_minecraft_protocol::frame::Translated;
use mcrs_minecraft_protocol::{Decode, Encode, VarInt};
use mcrs_minecraft_protocol_layout::Walker;
use mcrs_minecraft_protocol_serverbound::packet_ids::v776 as serverbound_v776;
use mcrs_minecraft_protocol_serverbound::packet_ids::v777 as serverbound_v777;
use mcrs_minecraft_protocol_translation::{Hop, Selector};
use mcrs_minecraft_protocol_translation_776::State;
use mcrs_minecraft_protocol_translation_core::Edits;
use mcrs_minecraft_protocol_translation_core::{
    Counters, Frame, HopContext, Malformed, Phase, Records, SessionState, Teleport, TranslateError,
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
        let session = Selector::default().session(Hop::V776).unwrap();
        let mut state = session.shared;
        state.phase = Phase::Game;
        Self {
            hop: session.table.steps()[1].hop,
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

    fn teleport(&mut self, id: i32, position: [f64; 3], look: Look, flags: RelativeFlags) {
        *self.state.teleport.edit() = Some(Teleport {
            id: VarInt(id),
            position: position.into(),
            look,
            flags,
        });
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
    let (mut seen, mut answers) = (0, 0);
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
        if id == serverbound_v776::play_serverbound::ACCEPT_TELEPORTATION {
            let teleport_id = VarInt::decode(&mut &*body).unwrap().0;
            let (mut answer, _) = rest[HEADER..].split_at(be(&rest[14..18]));
            let answer_id = VarInt::decode(&mut answer).unwrap().0;
            assert_eq!(
                answer_id,
                serverbound_v776::play_serverbound::MOVE_PLAYER_POS_ROT
            );
            let (position, look) = Decode::decode(&mut answer).unwrap();
            inbound.teleport(teleport_id, position, look, RelativeFlags::empty());
        }
        let out = inbound.send(id, body).unwrap();
        seen += 1;
        answers += usize::from(out.is_empty());
        let name = &older[usize::try_from(id).unwrap()];
        for (target, translated) in &out {
            let layout =
                layouts_777().packet(ConnectionState::Game, PacketSide::Serverbound, *target);
            let target = &newer[usize::try_from(*target).unwrap()];
            assert_eq!(target, name);
            match layout {
                Some(layout) => walker.body(&layout.layout, translated).unwrap(),
                None => assert_eq!(translated, body, "{name}"),
            }
        }
    }
    assert_eq!(seen, 280);
    assert_eq!(answers, 1, "the move that answers the one teleport");
    assert_eq!(inbound.dropped(), 0);
}

fn placement(position: [f64; 3], yaw: f32, pitch: f32) -> Vec<u8> {
    let mut out = Vec::new();
    (DVec3::from(position), Look { yaw, pitch })
        .encode(&mut out)
        .unwrap();
    out
}

#[test]
fn an_absolute_teleport_is_accepted_at_once_and_its_answer_is_not_a_move() {
    use serverbound_v776::play_serverbound as older;
    use serverbound_v777::play_serverbound as newer;
    let on_ground = |body: Vec<u8>| [body, vec![1]].concat();
    let mut inbound = Inbound::new();
    let look = Look {
        yaw: 90.0,
        pitch: 20.0,
    };
    let landed = placement([1.5, 74.0, 0.5], 90.0, 20.0);
    let accepted = Ok(vec![(
        newer::ACCEPT_TELEPORTATION,
        [var_int(300), landed.clone()].concat(),
    )]);
    inbound.teleport(300, [1.5, 74.0, 0.5], look, RelativeFlags::VELOCITY_X);
    for (reason, output) in [
        ("the accept", accepted.clone()),
        ("a repeated accept before the answer", Ok(vec![])),
    ] {
        let accept = inbound.send(older::ACCEPT_TELEPORTATION, &var_int(300));
        assert_eq!(accept, output, "{reason}");
    }
    assert_eq!(inbound.dropped(), 1);

    let between = [
        (older::PONG, newer::PONG, vec![0, 0, 0, 7]),
        (older::CLIENT_TICK_END, newer::CLIENT_TICK_END, vec![]),
        (
            older::MOVE_PLAYER_STATUS_ONLY,
            newer::MOVE_PLAYER_STATUS_ONLY,
            vec![1],
        ),
    ];
    for (id, native, body) in between {
        let passed = inbound.send(id, &body);
        assert_eq!(passed, Ok(vec![(native, body)]), "packet {id}");
    }
    let step = on_ground(placement([2.5, 74.0, 0.5], 90.0, 20.0));
    assert_eq!(
        inbound.send(older::MOVE_PLAYER_POS_ROT, &step),
        Ok(vec![(newer::MOVE_PLAYER_POS_ROT, step.clone())]),
        "a move to another position is not the answer"
    );
    let answer = on_ground(landed);
    assert_eq!(
        inbound.send(older::MOVE_PLAYER_POS_ROT, &answer),
        Ok(vec![]),
        "the answer"
    );
    assert_eq!(
        inbound.send(older::MOVE_PLAYER_POS_ROT, &answer),
        Ok(vec![(newer::MOVE_PLAYER_POS_ROT, answer.clone())]),
        "the move after the answer"
    );

    assert_eq!(
        inbound.send(older::ACCEPT_TELEPORTATION, &var_int(300)),
        accepted,
        "the server refuses a repeated accept after the answer"
    );
    let invalid = on_ground(placement([f64::NAN, 0.0, 0.0], 0.0, 0.0));
    assert_eq!(
        inbound.send(older::MOVE_PLAYER_POS_ROT, &invalid),
        Ok(vec![(newer::MOVE_PLAYER_POS_ROT, invalid.clone())]),
        "the server refuses an answer that is not finite"
    );
    assert_eq!(inbound.dropped(), 1);
}

#[test]
fn the_answer_of_the_client_gives_only_the_relative_values_of_an_accept() {
    use serverbound_v776::play_serverbound as older;
    use serverbound_v777::play_serverbound as newer;
    let mut inbound = Inbound::new();
    let look = Look {
        yaw: 90.0,
        pitch: 20.0,
    };
    let sent = [1.5, 74.0, 0.5];
    let answer = [placement([5.0, 6.0, 7.0], 8.0, 9.0), vec![0]].concat();
    let cases = [
        (RelativeFlags::YAW, 7, placement(sent, 8.0, 20.0)),
        (RelativeFlags::PITCH, 7, placement(sent, 90.0, 9.0)),
        (RelativeFlags::Y, 7, placement([1.5, 6.0, 0.5], 90.0, 20.0)),
        (
            RelativeFlags::POSITION,
            7,
            placement([5.0, 6.0, 7.0], 90.0, 20.0),
        ),
        (
            RelativeFlags::empty(),
            6,
            placement([5.0, 6.0, 7.0], 8.0, 9.0),
        ),
    ];
    for (flags, id, landed) in cases {
        inbound.teleport(7, sent, look, flags);
        let accept = inbound.send(older::ACCEPT_TELEPORTATION, &var_int(id));
        assert_eq!(accept, Ok(vec![]), "{flags:?} {id}: the accept waits");
        assert_eq!(
            inbound.send(older::CLIENT_TICK_END, &[]),
            Ok(vec![(newer::CLIENT_TICK_END, vec![])])
        );
        assert_eq!(
            inbound.send(older::MOVE_PLAYER_POS_ROT, &answer),
            Ok(vec![(
                newer::ACCEPT_TELEPORTATION,
                [var_int(id), landed].concat()
            )]),
            "{flags:?} {id}"
        );
        assert_eq!(
            inbound.send(older::MOVE_PLAYER_POS_ROT, &answer),
            Ok(vec![(newer::MOVE_PLAYER_POS_ROT, answer.clone())])
        );
    }
    assert_eq!(inbound.dropped(), 0);

    for id in [6, 7] {
        inbound
            .send(older::ACCEPT_TELEPORTATION, &var_int(id))
            .unwrap();
    }
    assert_eq!(inbound.dropped(), 1, "the accept 7 replaces the accept 6");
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

const NESTED_PAYLOAD: usize = 2 << 20;

fn nested_entity_data(depth: usize) -> NbtCompound {
    let mut data = NbtCompound::new();
    data.put_string("id", "minecraft:pig".into());
    data.put("data", NbtTag::ByteArray(vec![7; NESTED_PAYLOAD].into()));
    for _ in 0..depth {
        let mut components = NbtCompound::new();
        components.put_component("minecraft:entity_data", data);
        data = NbtCompound::new();
        data.put_string("id", "minecraft:pig".into());
        data.put_component("components", components);
    }
    data
}

fn bytes_to_send_nested(depth: usize) -> u64 {
    let pig = id(776, "minecraft:entity_type", "minecraft:pig");
    let component = id(
        776,
        "minecraft:data_component_type",
        "minecraft:entity_data",
    );
    let mut body = [
        vec![0, 36],
        var_int(1),
        var_int(id(776, "minecraft:item", "minecraft:pig_spawn_egg")),
        var_int(1),
        var_int(0),
        var_int(component),
        var_int(pig),
    ]
    .concat();
    nested_entity_data(depth).encode(&mut body).unwrap();
    let mut inbound = Inbound::new();
    let before = process_totals().bytes;
    let sent = inbound.send(
        serverbound_v776::play_serverbound::SET_CREATIVE_MODE_SLOT,
        &body,
    );
    let allocated = process_totals().bytes - before;
    assert_eq!(sent.map(|packets| packets.len()), Ok(1));
    allocated
}

#[test]
fn nesting_does_not_multiply_the_memory_of_a_creative_stack() {
    let flat = bytes_to_send_nested(1);
    let deep = bytes_to_send_nested(200);
    assert!(
        deep < flat + NESTED_PAYLOAD as u64,
        "depth 1 allocates {flat} bytes, depth 200 allocates {deep}"
    );
}
