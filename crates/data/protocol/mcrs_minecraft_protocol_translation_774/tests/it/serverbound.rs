use std::collections::BTreeMap;

use glam::DVec3;
use mcrs_minecraft_protocol::frame::Translated;
use mcrs_minecraft_protocol_field::LpVec3;
use mcrs_minecraft_protocol_translation_core::ids::v774::play_clientbound as clientbound;
use mcrs_minecraft_protocol_translation_core::ids::v774::play_serverbound as older;
use mcrs_minecraft_protocol_translation_core::ids::v775::play_clientbound as source;
use mcrs_minecraft_protocol_translation_core::ids::v775::play_serverbound as newer;
use mcrs_minecraft_protocol_translation_core::{
    Counters, Frame, Malformed, Phase, Records, TranslateError,
};

use crate::harness::{Packets, Session, counted, encoded, id, var_int};

const ENTITY: i32 = 12;
const OTHER_ENTITY: i32 = 13;
const MAIN_HAND: i32 = 0;
const OFF_HAND: i32 = 1;
const INTERACT: i32 = 0;
const ATTACK: i32 = 1;
const INTERACT_AT: i32 = 2;
const CHANGE_GAME_MODE: u8 = 3;
const SPECTATOR: f32 = 3.0;
const SURVIVAL: f32 = 0.0;
const SPECTATOR_MODE: u8 = 3;
const SURVIVAL_MODE: u8 = 0;

enum Step {
    Client(i32, Vec<u8>, Packets),
    GameMode(f32),
    Server(i32, i32, Vec<u8>),
}

fn spawn(mode: u8) -> Vec<u8> {
    [
        var_int(0),
        var_int(19),
        b"minecraft:overworld".to_vec(),
        7i64.to_be_bytes().to_vec(),
        vec![mode, 0xff, 0, 0, 0],
        var_int(0),
        var_int(63),
    ]
    .concat()
}

fn login(mode: u8) -> Vec<u8> {
    [
        42i32.to_be_bytes().to_vec(),
        vec![0],
        var_int(1),
        var_int(19),
        b"minecraft:overworld".to_vec(),
        var_int(20),
        var_int(10),
        var_int(10),
        vec![0, 1, 0],
        spawn(mode),
        vec![0],
    ]
    .concat()
}

fn interact(entity: i32, hand: i32, sneaking: bool) -> Vec<u8> {
    [
        var_int(entity),
        var_int(INTERACT),
        var_int(hand),
        vec![u8::from(sneaking)],
    ]
    .concat()
}

fn interact_at(entity: i32, at: [f32; 3], hand: i32) -> Vec<u8> {
    [
        var_int(entity),
        var_int(INTERACT_AT),
        at.iter().flat_map(|value| value.to_be_bytes()).collect(),
        var_int(hand),
        vec![0],
    ]
    .concat()
}

fn attack(entity: i32) -> Vec<u8> {
    [var_int(entity), var_int(ATTACK), vec![1]].concat()
}

fn newer_interact(entity: i32, hand: i32, at: DVec3, sneaking: bool) -> (i32, Vec<u8>) {
    (
        newer::INTERACT,
        [
            var_int(entity),
            var_int(hand),
            encoded(&LpVec3(at)),
            vec![u8::from(sneaking)],
        ]
        .concat(),
    )
}

#[test]
fn interact_takes_the_26_1_form() {
    let at = DVec3::new(0.5, 1.25, -0.25);
    let swing = [var_int(MAIN_HAND)].concat();
    let cases: [(&str, Vec<Step>, u64); 3] = [
        (
            "an interact at keeps its location and the interact after it is removed without a count",
            vec![
                Step::Client(
                    older::INTERACT,
                    interact_at(ENTITY, [0.5, 1.25, -0.25], MAIN_HAND),
                    vec![newer_interact(ENTITY, MAIN_HAND, at, false)],
                ),
                Step::Client(older::INTERACT, interact(ENTITY, MAIN_HAND, false), vec![]),
            ],
            0,
        ),
        (
            "an interact with another entity or hand after an interact at is kept",
            vec![
                Step::Client(
                    older::INTERACT,
                    interact_at(ENTITY, [0.5, 1.25, -0.25], MAIN_HAND),
                    vec![newer_interact(ENTITY, MAIN_HAND, at, false)],
                ),
                Step::Client(
                    older::INTERACT,
                    interact(ENTITY, OFF_HAND, true),
                    vec![newer_interact(ENTITY, OFF_HAND, DVec3::ZERO, true)],
                ),
                Step::Client(
                    older::INTERACT,
                    interact(OTHER_ENTITY, MAIN_HAND, false),
                    vec![newer_interact(OTHER_ENTITY, MAIN_HAND, DVec3::ZERO, false)],
                ),
            ],
            0,
        ),
        (
            "another serverbound packet between them keeps the interact",
            vec![
                Step::Client(
                    older::INTERACT,
                    interact_at(ENTITY, [0.5, 1.25, -0.25], MAIN_HAND),
                    vec![newer_interact(ENTITY, MAIN_HAND, at, false)],
                ),
                Step::Client(older::SWING, swing.clone(), vec![(newer::SWING, swing)]),
                Step::Client(
                    older::INTERACT,
                    interact(ENTITY, MAIN_HAND, false),
                    vec![newer_interact(ENTITY, MAIN_HAND, DVec3::ZERO, false)],
                ),
            ],
            0,
        ),
    ];
    run(cases);
}

fn run<const N: usize>(cases: [(&str, Vec<Step>, u64); N]) {
    for (name, steps, dropped) in cases {
        let mut session = Session::new();
        for step in steps {
            match step {
                Step::Client(id, body, expected) => {
                    assert_eq!(session.up(Phase::Game, id, &body), expected, "{name}");
                }
                Step::GameMode(mode) => {
                    let body = [vec![CHANGE_GAME_MODE], mode.to_be_bytes().to_vec()].concat();
                    let got = session.down(Phase::Game, source::GAME_EVENT, &body);
                    assert_eq!(got, [(clientbound::GAME_EVENT, body)], "{name}");
                }
                Step::Server(id, target, body) => {
                    let got = session.down(Phase::Game, id, &body);
                    assert_eq!(got, [(target, body)], "{name}");
                }
            }
        }
        assert_eq!(session.counters(), counted(dropped, 0), "{name}");
    }
}

#[test]
fn an_attack_follows_the_game_mode() {
    let cases: [(&str, Vec<Step>, u64); 4] = [
        (
            "an attack of a player who is not a spectator is an attack",
            vec![
                Step::GameMode(SURVIVAL),
                Step::Client(
                    older::INTERACT,
                    attack(ENTITY),
                    vec![(newer::ATTACK, var_int(ENTITY))],
                ),
            ],
            0,
        ),
        (
            "an attack of a spectator spectates the entity",
            vec![
                Step::GameMode(SPECTATOR),
                Step::Client(
                    older::INTERACT,
                    attack(ENTITY),
                    vec![(newer::SPECTATE_ENTITY, var_int(ENTITY))],
                ),
            ],
            0,
        ),
        (
            "a login as a spectator makes an attack spectate",
            vec![
                Step::Server(source::LOGIN, clientbound::LOGIN, login(SPECTATOR_MODE)),
                Step::Client(
                    older::INTERACT,
                    attack(ENTITY),
                    vec![(newer::SPECTATE_ENTITY, var_int(ENTITY))],
                ),
            ],
            0,
        ),
        (
            "a respawn out of spectator makes an attack attack again",
            vec![
                Step::Server(source::LOGIN, clientbound::LOGIN, login(SPECTATOR_MODE)),
                Step::Server(source::RESPAWN, clientbound::RESPAWN, spawn(SURVIVAL_MODE)),
                Step::Client(
                    older::INTERACT,
                    attack(ENTITY),
                    vec![(newer::ATTACK, var_int(ENTITY))],
                ),
            ],
            0,
        ),
    ];
    run(cases);
}

fn hashed(protocol: i32, item: &str, component: &str) -> Vec<u8> {
    [
        vec![1],
        var_int(id(protocol, "minecraft:item", item)),
        var_int(1),
        var_int(1),
        var_int(id(protocol, "minecraft:data_component_type", component)),
        0x0102_0304i32.to_be_bytes().to_vec(),
        var_int(0),
    ]
    .concat()
}

#[test]
fn a_container_click_maps_its_item_and_component_ids() {
    let click = |protocol| {
        [
            var_int(1),
            var_int(2),
            3i16.to_be_bytes().to_vec(),
            vec![0],
            var_int(0),
            var_int(1),
            3i16.to_be_bytes().to_vec(),
            hashed(protocol, "minecraft:potion", "minecraft:map_id"),
            hashed(protocol, "minecraft:filled_map", "minecraft:profile"),
        ]
        .concat()
    };
    let mut session = Session::new();
    let got = session.up(Phase::Game, older::CONTAINER_CLICK, &click(774));
    assert_eq!(got, [(newer::CONTAINER_CLICK, click(775))]);
}

#[test]
fn an_unknown_serverbound_id_is_malformed() {
    let path = format!(
        "{}/assets/mcrs/protocol_translation/774/packets.json",
        env!("MCRS_WORKSPACE_ROOT")
    );
    let mut packets: BTreeMap<String, Vec<String>> =
        serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let unknown = i32::try_from(packets.remove("play/serverbound").unwrap().len()).unwrap();
    let mut session = Session::new();
    let mut buf = Vec::new();
    let translated = mcrs_minecraft_protocol_translation_774::up(
        &session.hop,
        &mut session.state,
        Phase::Game,
        Frame {
            id: unknown,
            body: &[1, 2, 3],
        },
        &mut Records { buf: &mut buf },
    );
    assert_eq!(translated, Ok(Translated::Unchanged));
    assert_eq!(session.counters(), Counters::default());
    assert_eq!(
        session.hop.plans.up(Phase::Game).unwrap().renumber(unknown),
        Err(TranslateError::Malformed(Malformed::UnknownPacket(unknown)))
    );
}
