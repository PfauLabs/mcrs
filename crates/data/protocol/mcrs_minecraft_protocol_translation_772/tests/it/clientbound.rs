use glam::DVec3;
use mcrs_minecraft_protocol_clientbound::packet_ids::v772::play_clientbound as target;
use mcrs_minecraft_protocol_clientbound::packet_ids::v773::play_clientbound as source;
use mcrs_minecraft_protocol_field::LpVec3;
use mcrs_minecraft_protocol_translation_core::Phase;
use mcrs_minecraft_snbt::parse_tag;

use crate::harness::{Session, counted, encoded, id, var_int};

const ENTITY: i32 = 9;
const MAINHAND: u8 = 0;
const POSITION: i64 = 0x0123_4567;
const ABSOLUTE: u8 = 0;
const RELATIVE: u8 = 1;
const NO_KNOCKBACK: u8 = 0;
const NO_BLOCK_PARTICLES: i32 = 0;
const PARTICLE_HEAD: usize = 46;
const MINED: i32 = 0;
const CRAFTED: i32 = 1;
const KILLED: i32 = 6;
const ROOT: u8 = 0;
const LITERAL: u8 = 1;

fn sound(protocol: i32, key: &str) -> Vec<u8> {
    var_int(id(protocol, "minecraft:sound_event", key) + 1)
}

fn particle(protocol: i32, key: &str) -> Vec<u8> {
    var_int(id(protocol, "minecraft:particle_type", key))
}

fn stats(protocol: i32) -> Vec<u8> {
    [
        var_int(3),
        var_int(MINED),
        var_int(id(protocol, "minecraft:block", "minecraft:obsidian")),
        var_int(4),
        var_int(CRAFTED),
        var_int(id(protocol, "minecraft:item", "minecraft:bookshelf")),
        var_int(5),
        var_int(KILLED),
        var_int(id(protocol, "minecraft:entity_type", "minecraft:cow")),
        var_int(6),
    ]
    .concat()
}

fn commands() -> Vec<u8> {
    [
        var_int(2),
        vec![ROOT],
        var_int(1),
        var_int(1),
        vec![LITERAL],
        var_int(0),
        encoded(&"hello"),
        var_int(0),
    ]
    .concat()
}

fn explosion(protocol: i32) -> Vec<u8> {
    let center: Vec<u8> = [1.0f64, 2.0, 3.0]
        .iter()
        .flat_map(|value| value.to_be_bytes())
        .collect();
    let size = [4.0f32.to_be_bytes(), 12i32.to_be_bytes()].concat();
    let tail = [
        vec![NO_KNOCKBACK],
        particle(protocol, "minecraft:explosion"),
        sound(protocol, "minecraft:entity.generic.explode"),
    ]
    .concat();
    if protocol == 773 {
        [center, size, tail, var_int(NO_BLOCK_PARTICLES)].concat()
    } else {
        [center, tail].concat()
    }
}

fn equipment(protocol: i32) -> Vec<u8> {
    [
        var_int(ENTITY),
        vec![MAINHAND],
        var_int(1),
        var_int(id(protocol, "minecraft:item", "minecraft:bookshelf")),
        var_int(0),
        var_int(0),
    ]
    .concat()
}

fn rotation(yaw: f32, yaw_flag: u8, pitch: f32, pitch_flag: u8) -> Vec<u8> {
    [
        yaw.to_be_bytes().to_vec(),
        vec![yaw_flag],
        pitch.to_be_bytes().to_vec(),
        vec![pitch_flag],
    ]
    .concat()
}

fn angles(yaw: f32, pitch: f32) -> Vec<u8> {
    [yaw.to_be_bytes(), pitch.to_be_bytes()].concat()
}

#[test]
fn ids_in_play_packets_take_the_1_21_8_form() {
    let sound_tail = vec![7; 29];
    let particle_head = vec![3; PARTICLE_HEAD];
    let cases: [(&str, i32, Vec<u8>, i32, Vec<u8>); 7] = [
        (
            "a sound renumbers",
            source::SOUND,
            [
                sound(773, "minecraft:entity.cat.ambient"),
                sound_tail.clone(),
            ]
            .concat(),
            target::SOUND,
            [
                sound(772, "minecraft:entity.cat.ambient"),
                sound_tail.clone(),
            ]
            .concat(),
        ),
        (
            "a source-only sound of an entity takes its substitute",
            source::SOUND_ENTITY,
            [
                sound(773, "minecraft:block.copper_chest.open"),
                sound_tail.clone(),
            ]
            .concat(),
            target::SOUND_ENTITY,
            [sound(772, "minecraft:block.chest.open"), sound_tail].concat(),
        ),
        (
            "an explosion loses its size and its block particles",
            source::EXPLODE,
            explosion(773),
            target::EXPLODE,
            explosion(772),
        ),
        (
            "statistics map their blocks, items and entity types",
            source::AWARD_STATS,
            stats(773),
            target::AWARD_STATS,
            stats(772),
        ),
        (
            "a particle takes its 1.21.8 id",
            source::LEVEL_PARTICLES,
            [particle_head.clone(), particle(773, "minecraft:crit")].concat(),
            target::LEVEL_PARTICLES,
            [particle_head, particle(772, "minecraft:crit")].concat(),
        ),
        (
            "the equipment of an entity takes the item ids",
            source::SET_EQUIPMENT,
            equipment(773),
            target::SET_EQUIPMENT,
            equipment(772),
        ),
        (
            "a command tree keeps its nodes",
            source::COMMANDS,
            commands(),
            target::COMMANDS,
            commands(),
        ),
    ];
    for (name, source_id, body, target_id, expected) in cases {
        let mut session = Session::new();
        let got = session.down(Phase::Game, source_id, &body);
        assert_eq!(got, [(target_id, expected)], "{name}");
        assert_eq!(session.counters(), counted(0, 0), "{name}");
    }
}

#[test]
fn a_relative_rotation_adds_to_the_kept_rotation_of_the_player() {
    let mut session = Session::new();
    let absolute = session.down(
        Phase::Game,
        source::PLAYER_ROTATION,
        &rotation(30.0, ABSOLUTE, 40.0, ABSOLUTE),
    );
    assert_eq!(absolute, [(target::PLAYER_ROTATION, angles(30.0, 40.0))]);
    assert_eq!(session.counters(), counted(0, 0));
    let relative = session.down(
        Phase::Game,
        source::PLAYER_ROTATION,
        &rotation(-20.0, RELATIVE, -45.0, RELATIVE),
    );
    assert_eq!(relative, [(target::PLAYER_ROTATION, angles(10.0, -5.0))]);
    assert_eq!(session.counters(), counted(0, 1));
}

#[test]
fn packets_without_a_1_21_8_form_lose_their_new_fields_or_are_dropped() {
    let chat = |snbt: &str| [encoded(&parse_tag(snbt).unwrap()), vec![0]].concat();
    let cases: [(&str, i32, Vec<u8>, Option<(i32, Vec<u8>)>, (u64, u64)); 6] = [
        (
            "an object content becomes its key in brackets",
            source::SYSTEM_CHAT,
            chat("{type:\"object\",sprite:\"minecraft:item/apple\"}"),
            Some((
                target::SYSTEM_CHAT,
                chat("{text:\"[minecraft:item/apple]\"}"),
            )),
            (0, 1),
        ),
        (
            "the spawn position loses its dimension and its pitch",
            source::SET_DEFAULT_SPAWN_POSITION,
            [
                encoded(&"minecraft:overworld"),
                POSITION.to_be_bytes().to_vec(),
                45.0f32.to_be_bytes().to_vec(),
                30.0f32.to_be_bytes().to_vec(),
            ]
            .concat(),
            Some((
                target::SET_DEFAULT_SPAWN_POSITION,
                [
                    POSITION.to_be_bytes().to_vec(),
                    45.0f32.to_be_bytes().to_vec(),
                ]
                .concat(),
            )),
            (0, 1),
        ),
        (
            "the motion of an entity becomes a clamped short velocity",
            source::SET_ENTITY_MOTION,
            [
                var_int(ENTITY),
                encoded(&LpVec3(DVec3::new(0.0, -5.0, 0.0))),
            ]
            .concat(),
            Some((
                target::SET_ENTITY_MOTION,
                [var_int(ENTITY), encoded(&[0i16, -31_200, 0])].concat(),
            )),
            (0, 0),
        ),
        (
            "a team of the server with the name of the NPC team is dropped",
            source::SET_PLAYER_TEAM,
            [encoded(&"mcrs.npc"), vec![1]].concat(),
            None,
            (1, 0),
        ),
        (
            "a debug event is dropped",
            source::DEBUG_EVENT,
            vec![0],
            None,
            (1, 0),
        ),
        (
            "a highlight of a game test is dropped",
            source::GAME_TEST_HIGHLIGHT_POS,
            [POSITION.to_be_bytes(), POSITION.to_be_bytes()].concat(),
            None,
            (1, 0),
        ),
    ];
    for (name, id, body, expected, (dropped, degraded)) in cases {
        let mut session = Session::new();
        let got = session.down(Phase::Game, id, &body);
        let expected: Vec<_> = expected.into_iter().collect();
        assert_eq!(got, expected, "{name}");
        assert_eq!(session.counters(), counted(dropped, degraded), "{name}");
    }
}
