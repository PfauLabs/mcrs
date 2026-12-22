use mcrs_minecraft_protocol_clientbound::packet_ids::v772::play_clientbound as target;
use mcrs_minecraft_protocol_clientbound::packet_ids::v773::play_clientbound as source;
use mcrs_minecraft_protocol_translation_core::{Counters, Phase};

use crate::harness::{Session, counted, id, var_int};

const ENTITY: i32 = 9;
const UUID: u128 = 0x0102_0304_0506_0708_090a_0b0c_0d0e_0f10;
const NAME: &str = "npc-00000009";
const TEAM: &str = "mcrs.npc";
const END: u8 = 0xFF;
const ANGLES: [u8; 3] = [1, 2, 3];
const ADD_PLAYER: u8 = 0x01;
const CREATE: u8 = 0;
const LEAVE: u8 = 4;
const NBT_STRING: u8 = 8;

fn string(value: &str) -> Vec<u8> {
    [
        var_int(i32::try_from(value.len()).unwrap()),
        value.as_bytes().to_vec(),
    ]
    .concat()
}

fn nbt_string(value: &str) -> Vec<u8> {
    [
        vec![NBT_STRING],
        u16::try_from(value.len()).unwrap().to_be_bytes().to_vec(),
        value.as_bytes().to_vec(),
    ]
    .concat()
}

fn position() -> Vec<u8> {
    [1.0f64, 64.0, -3.0]
        .iter()
        .flat_map(|value| value.to_be_bytes())
        .collect()
}

fn mannequin() -> Vec<u8> {
    [
        var_int(ENTITY),
        UUID.to_be_bytes().to_vec(),
        var_int(id(773, "minecraft:entity_type", "minecraft:mannequin")),
        position(),
        vec![0],
        ANGLES.to_vec(),
        var_int(0),
    ]
    .concat()
}

fn data() -> Vec<u8> {
    [var_int(ENTITY), vec![0, 0, 0x20], vec![END]].concat()
}

fn spawned() -> Vec<(i32, Vec<u8>)> {
    vec![
        (
            target::PLAYER_INFO_UPDATE,
            [
                vec![ADD_PLAYER],
                var_int(1),
                UUID.to_be_bytes().to_vec(),
                string(NAME),
                var_int(0),
            ]
            .concat(),
        ),
        (
            target::SET_PLAYER_TEAM,
            [
                string(TEAM),
                vec![CREATE],
                nbt_string(TEAM),
                vec![3],
                var_int(1),
                var_int(1),
                var_int(21),
                nbt_string(""),
                nbt_string(""),
                var_int(1),
                string(NAME),
            ]
            .concat(),
        ),
        (
            target::ADD_ENTITY,
            [
                var_int(ENTITY),
                UUID.to_be_bytes().to_vec(),
                var_int(id(772, "minecraft:entity_type", "minecraft:player")),
                position(),
                ANGLES.to_vec(),
                var_int(0),
                vec![0; 6],
            ]
            .concat(),
        ),
        (target::SET_ENTITY_DATA, data()),
    ]
}

fn emulated(emulated: u64) -> Counters {
    Counters {
        emulated,
        ..Counters::default()
    }
}

#[test]
fn a_mannequin_in_a_bundle_spawns_as_a_listed_player_before_its_data() {
    let mut session = Session::new();
    session.spawned(ENTITY, "minecraft:mannequin");
    let delimiter = session.down(Phase::Game, source::BUNDLE_DELIMITER, &[]);
    assert_eq!(delimiter, [(target::BUNDLE_DELIMITER, Vec::new())]);
    assert_eq!(
        session.down(Phase::Game, source::ADD_ENTITY, &mannequin()),
        []
    );
    assert_eq!(
        session.down(Phase::Game, source::SET_ENTITY_DATA, &data()),
        spawned()
    );
    assert_eq!(
        session.down(Phase::Game, source::BUNDLE_DELIMITER, &[]),
        [(target::BUNDLE_DELIMITER, Vec::new())]
    );
    assert_eq!(session.counters(), emulated(1));
    let removed = session.down(
        Phase::Game,
        source::REMOVE_ENTITIES,
        &[var_int(1), var_int(ENTITY)].concat(),
    );
    assert_eq!(
        removed,
        [
            (
                target::REMOVE_ENTITIES,
                [var_int(1), var_int(ENTITY)].concat()
            ),
            (
                target::PLAYER_INFO_REMOVE,
                [var_int(1), UUID.to_be_bytes().to_vec()].concat()
            ),
            (
                target::SET_PLAYER_TEAM,
                [string(TEAM), vec![LEAVE], var_int(1), string(NAME)].concat()
            ),
        ]
    );
    assert_eq!(session.level_end(), []);
}

#[test]
fn a_level_end_removes_the_list_entry_of_each_npc() {
    let mut session = Session::new();
    session.spawned(ENTITY, "minecraft:mannequin");
    let got = session.down(Phase::Game, source::ADD_ENTITY, &mannequin());
    assert_eq!(got, spawned()[..3]);
    assert_eq!(
        session.level_end(),
        [(
            target::PLAYER_INFO_REMOVE,
            [var_int(1), UUID.to_be_bytes().to_vec()].concat()
        )]
    );
    assert_eq!(session.level_end(), []);
}

#[test]
fn a_mannequin_over_the_entity_limit_is_dropped() {
    let mut session = Session::new();
    let got = session.down(Phase::Game, source::ADD_ENTITY, &mannequin());
    assert_eq!(got, []);
    assert_eq!(session.counters(), counted(1, 0));
}

#[test]
fn a_mannequin_that_comes_again_in_a_bundle_loses_its_old_entry_before_the_new_spawn() {
    let mut session = Session::new();
    session.spawned(ENTITY, "minecraft:mannequin");
    session.down(Phase::Game, source::ADD_ENTITY, &mannequin());
    session.down(Phase::Game, source::BUNDLE_DELIMITER, &[]);
    assert_eq!(
        session.down(Phase::Game, source::ADD_ENTITY, &mannequin()),
        [
            (
                target::PLAYER_INFO_REMOVE,
                [var_int(1), UUID.to_be_bytes().to_vec()].concat()
            ),
            (
                target::SET_PLAYER_TEAM,
                [string(TEAM), vec![LEAVE], var_int(1), string(NAME)].concat()
            ),
        ]
    );
    let ids: Vec<i32> = session
        .down(Phase::Game, source::SET_ENTITY_DATA, &data())
        .into_iter()
        .map(|(id, _)| id)
        .collect();
    assert_eq!(
        ids,
        [
            target::PLAYER_INFO_UPDATE,
            target::SET_PLAYER_TEAM,
            target::ADD_ENTITY,
            target::SET_ENTITY_DATA,
        ]
    );
}
