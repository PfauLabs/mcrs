use glam::DVec3;
use mcrs_minecraft_protocol_clientbound::packet_ids::v772::play_clientbound as target;
use mcrs_minecraft_protocol_clientbound::packet_ids::v773::play_clientbound as source;
use mcrs_minecraft_protocol_field::LpVec3;
use mcrs_minecraft_protocol_translation_core::Phase;
use mcrs_minecraft_snbt::parse_tag;

use crate::harness::{Session, counted, encoded, id, var_int};

const ENTITY: i32 = 9;
const PLAYER: i32 = 4;
const END: u8 = 0xFF;
const BYTE: i32 = 0;
const BOOLEAN: i32 = 8;
const COMPOUND: i32 = 16;
const OPTIONAL_UNSIGNED_INT: i32 = 19;
const OPTIONAL_UNSIGNED_INT_1_21_8: i32 = 20;
const VECTOR: i32 = 34;
const VECTOR_1_21_8: i32 = 33;
const ON_SHELF: u8 = 9;
const FIXED: u8 = 8;
const UUID: u128 = 0x0102_0304_0506_0708_090a_0b0c_0d0e_0f10;

fn entry(index: u8, serializer: i32, value: &[u8]) -> Vec<u8> {
    [vec![index], var_int(serializer), value.to_vec()].concat()
}

fn data(entity: i32, entries: &[Vec<u8>]) -> Vec<u8> {
    [var_int(entity), entries.concat(), vec![END]].concat()
}

fn parrot(snbt: &str) -> Vec<u8> {
    encoded(&parse_tag(snbt).unwrap())
}

#[test]
fn entity_data_moves_the_indices_and_serializers_of_the_1_21_8_layout() {
    let vector: Vec<u8> = [0.5f32, 1.0, -2.0]
        .iter()
        .flat_map(|value| value.to_be_bytes())
        .collect();
    let cases: [(&str, Option<&str>, Vec<u8>, Option<Vec<u8>>, (u64, u64)); 6] = [
        (
            "the player indices swap and a shoulder parrot becomes a compound",
            None,
            data(
                PLAYER,
                &[
                    entry(15, BYTE, &[0]),
                    entry(16, BYTE, &[0x7F]),
                    entry(17, BOOLEAN, &[1]),
                    entry(19, OPTIONAL_UNSIGNED_INT, &var_int(3)),
                    entry(20, OPTIONAL_UNSIGNED_INT, &var_int(0)),
                ],
            ),
            Some(data(
                PLAYER,
                &[
                    entry(18, BYTE, &[0]),
                    entry(17, BYTE, &[0x7F]),
                    entry(15, BOOLEAN, &[1]),
                    entry(19, COMPOUND, &parrot("{id:\"minecraft:parrot\",Variant:2}")),
                    entry(20, COMPOUND, &parrot("{}")),
                ],
            )),
            (0, 0),
        ),
        (
            "a vector moves down by one and a shifted serializer moves up by one",
            Some("minecraft:block_display"),
            data(
                ENTITY,
                &[
                    entry(11, VECTOR, &vector),
                    entry(12, OPTIONAL_UNSIGNED_INT, &var_int(0)),
                ],
            ),
            Some(data(
                ENTITY,
                &[
                    entry(11, VECTOR_1_21_8, &vector),
                    entry(12, OPTIONAL_UNSIGNED_INT_1_21_8, &var_int(0)),
                ],
            )),
            (0, 0),
        ),
        (
            "a copper golem keeps only the indices of an iron golem",
            Some("minecraft:copper_golem"),
            data(ENTITY, &[entry(0, BYTE, &[0]), entry(16, BYTE, &[1])]),
            Some(data(ENTITY, &[entry(0, BYTE, &[0])])),
            (0, 0),
        ),
        (
            "an item display on a shelf becomes fixed",
            Some("minecraft:item_display"),
            data(ENTITY, &[entry(24, BYTE, &[ON_SHELF])]),
            Some(data(ENTITY, &[entry(24, BYTE, &[FIXED])])),
            (0, 1),
        ),
        (
            "a packet with only removed indices is dropped",
            Some("minecraft:copper_golem"),
            data(ENTITY, &[entry(16, BYTE, &[1])]),
            None,
            (1, 0),
        ),
        (
            "an entity of an unknown type with a high index is dropped",
            None,
            data(ENTITY, &[entry(15, BOOLEAN, &[1])]),
            None,
            (1, 0),
        ),
    ];
    for (name, kind, body, expected, (dropped, degraded)) in cases {
        let mut session = Session::new();
        session.state.player = Some(PLAYER);
        if let Some(kind) = kind {
            session.spawned(ENTITY, kind);
        }
        let got = session.down(Phase::Game, source::SET_ENTITY_DATA, &body);
        let expected: Vec<_> = expected
            .map(|body| (target::SET_ENTITY_DATA, body))
            .into_iter()
            .collect();
        assert_eq!(got, expected, "{name}");
        assert_eq!(session.counters(), counted(dropped, degraded), "{name}");
    }
}

#[test]
fn an_added_entity_takes_a_clamped_short_velocity() {
    let spawn = |protocol: i32, tail: Vec<u8>| {
        [
            var_int(ENTITY),
            UUID.to_be_bytes().to_vec(),
            var_int(id(protocol, "minecraft:entity_type", "minecraft:pig")),
            [1.0f64, 64.0, -3.0]
                .iter()
                .flat_map(|value| value.to_be_bytes())
                .collect(),
            tail,
        ]
        .concat()
    };
    let newer = spawn(
        773,
        [
            encoded(&LpVec3(DVec3::new(5.0, -5.0, 0.0))),
            vec![1, 2, 3],
            var_int(0),
        ]
        .concat(),
    );
    let older = spawn(
        772,
        [vec![1, 2, 3], var_int(0), encoded(&[31_200i16, -31_200, 0])].concat(),
    );
    let mut session = Session::new();
    let got = session.down(Phase::Game, source::ADD_ENTITY, &newer);
    assert_eq!(got, [(target::ADD_ENTITY, older)]);
    assert_eq!(session.counters(), counted(0, 0));
}

#[test]
fn the_movement_of_an_entity_keeps_its_body_under_the_1_21_8_id() {
    let body = |tail: Vec<u8>| [var_int(ENTITY), tail].concat();
    let doubles = |values: &[f64]| -> Vec<u8> {
        values
            .iter()
            .flat_map(|value| value.to_be_bytes())
            .collect()
    };
    let floats = [90.0f32, -10.0]
        .iter()
        .flat_map(|value| value.to_be_bytes())
        .collect::<Vec<u8>>();
    let cases = [
        (
            source::MOVE_ENTITY_POS,
            target::MOVE_ENTITY_POS,
            body([encoded(&[4096i16, 0, -4096]), vec![1]].concat()),
        ),
        (
            source::MOVE_ENTITY_POS_ROT,
            target::MOVE_ENTITY_POS_ROT,
            body([encoded(&[4096i16, 0, -4096]), vec![64, 32, 1]].concat()),
        ),
        (
            source::MOVE_ENTITY_ROT,
            target::MOVE_ENTITY_ROT,
            body(vec![64, 32, 1]),
        ),
        (source::ROTATE_HEAD, target::ROTATE_HEAD, body(vec![64])),
        (
            source::ENTITY_POSITION_SYNC,
            target::ENTITY_POSITION_SYNC,
            body(
                [
                    doubles(&[1.0, 64.0, -3.0, 0.0, 0.0, 0.0]),
                    floats.clone(),
                    vec![1],
                ]
                .concat(),
            ),
        ),
        (
            source::TELEPORT_ENTITY,
            target::TELEPORT_ENTITY,
            body(
                [
                    doubles(&[1.0, 64.0, -3.0, 0.0, 0.0, 0.0]),
                    floats.clone(),
                    0i32.to_be_bytes().to_vec(),
                    vec![1],
                ]
                .concat(),
            ),
        ),
    ];
    for (newer, older, packet) in cases {
        let mut session = Session::new();
        let got = session.down(Phase::Game, newer, &packet);
        assert_eq!(got, [(older, packet)], "{newer}");
        assert_eq!(session.counters(), counted(0, 0), "{newer}");
    }
}
