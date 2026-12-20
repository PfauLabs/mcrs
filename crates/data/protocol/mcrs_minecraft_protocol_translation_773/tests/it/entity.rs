use mcrs_minecraft_protocol::VarLong;
use mcrs_minecraft_protocol_clientbound::packet_ids::v773::play_clientbound as target;
use mcrs_minecraft_protocol_clientbound::packet_ids::v774::play_clientbound as source;
use mcrs_minecraft_protocol_translation_core::Phase;

use crate::harness::{Packets, Session, counted, encoded, var_int};

const ENTITY: i32 = 9;
const PLAYER: i32 = 4;
const END: u8 = 0xFF;
const BYTE: i32 = 0;
const INT: i32 = 1;
const LONG: i32 = 2;
const BOOLEAN: i32 = 8;
const VECTOR: i32 = 35;
const VECTOR_1_21_10: i32 = 34;
const QUATERNION: i32 = 36;
const QUATERNION_1_21_10: i32 = 35;
const HUMANOID_ARM: i32 = 38;
const ZOMBIE_NAUTILUS_VARIANT: i32 = 28;
const BEE_ANGER: u8 = 18;
const LEFT: i32 = 0;

fn entry(index: u8, serializer: i32, value: &[u8]) -> Vec<u8> {
    [vec![index], var_int(serializer), value.to_vec()].concat()
}

fn data(entity: i32, entries: &[Vec<u8>]) -> Vec<u8> {
    [var_int(entity), entries.concat(), vec![END]].concat()
}

fn floats(values: &[f32]) -> Vec<u8> {
    values
        .iter()
        .flat_map(|value| value.to_be_bytes())
        .collect()
}

#[test]
fn entity_data_moves_its_serializers_and_keeps_the_layout_of_a_substitute() {
    let vector = floats(&[0.5, 1.0, -2.0]);
    let quaternion = floats(&[0.0, 0.0, 0.0, 1.0]);
    let cases: [(&str, Option<&str>, Vec<u8>, Option<Vec<u8>>, u64); 6] = [
        (
            "the main arm of a player becomes a byte",
            None,
            data(PLAYER, &[entry(15, HUMANOID_ARM, &var_int(LEFT))]),
            Some(data(PLAYER, &[entry(15, BYTE, &[0])])),
            0,
        ),
        (
            "a vector and a quaternion move down by one",
            Some("minecraft:block_display"),
            data(
                ENTITY,
                &[
                    entry(11, VECTOR, &vector),
                    entry(13, QUATERNION, &quaternion),
                ],
            ),
            Some(data(
                ENTITY,
                &[
                    entry(11, VECTOR_1_21_10, &vector),
                    entry(13, QUATERNION_1_21_10, &quaternion),
                ],
            )),
            0,
        ),
        (
            "a nautilus keeps only the indices of a squid",
            Some("minecraft:nautilus"),
            data(
                ENTITY,
                &[
                    entry(16, BOOLEAN, &[1]),
                    entry(17, BYTE, &[4]),
                    entry(19, BOOLEAN, &[1]),
                ],
            ),
            Some(data(ENTITY, &[entry(16, BOOLEAN, &[1])])),
            0,
        ),
        (
            "the variant of a zombie nautilus is removed without a count",
            Some("minecraft:zombie_nautilus"),
            data(
                ENTITY,
                &[
                    entry(0, BYTE, &[0]),
                    entry(20, ZOMBIE_NAUTILUS_VARIANT, &var_int(1)),
                ],
            ),
            Some(data(ENTITY, &[entry(0, BYTE, &[0])])),
            0,
        ),
        (
            "a packet with only removed indices is dropped",
            Some("minecraft:nautilus"),
            data(ENTITY, &[entry(17, BYTE, &[4])]),
            None,
            1,
        ),
        (
            "an entity of an unknown type with a high index is dropped",
            None,
            data(ENTITY, &[entry(16, BOOLEAN, &[1])]),
            None,
            1,
        ),
    ];
    for (name, kind, body, expected, dropped) in cases {
        let mut session = Session::new();
        session.state.player = Some(PLAYER);
        if let Some(kind) = kind {
            let native = session.native_entity(kind);
            session.state.entities.insert(ENTITY, native);
        }
        let got = session.down(Phase::Game, source::SET_ENTITY_DATA, &body);
        let expected: Vec<_> = expected
            .map(|body| (target::SET_ENTITY_DATA, body))
            .into_iter()
            .collect();
        assert_eq!(got, expected, "{name}");
        assert_eq!(session.counters(), counted(dropped, 0), "{name}");
    }
}

enum Step {
    Time(i64, bool),
    Anger(i64, i32),
    Remove,
}

fn set_time(game_time: i64) -> Vec<u8> {
    [
        game_time.to_be_bytes().to_vec(),
        game_time.to_be_bytes().to_vec(),
        vec![1],
    ]
    .concat()
}

fn anger(serializer: i32, value: &[u8]) -> Vec<u8> {
    data(ENTITY, &[entry(BEE_ANGER, serializer, value)])
}

fn ended() -> (i32, Vec<u8>) {
    (target::SET_ENTITY_DATA, anger(INT, &var_int(0)))
}

#[test]
fn anger_takes_the_remaining_time_and_ends_at_a_due_set_time() {
    let sequences: [(&str, Vec<Step>); 5] = [
        (
            "an anger ends at the first set time at or after its end",
            vec![
                Step::Time(100, false),
                Step::Anger(160, 60),
                Step::Time(150, false),
                Step::Time(170, true),
                Step::Time(190, false),
            ],
        ),
        (
            "an anger before any set time takes its end time",
            vec![Step::Anger(40, 40), Step::Time(40, true)],
        ),
        (
            "the end value of the server writes zero and keeps no end",
            vec![
                Step::Time(100, false),
                Step::Anger(160, 60),
                Step::Anger(-1, 0),
                Step::Time(200, false),
            ],
        ),
        (
            "a past end time writes zero",
            vec![
                Step::Time(100, false),
                Step::Anger(80, 0),
                Step::Time(120, false),
            ],
        ),
        (
            "a removed entity has no added packet",
            vec![
                Step::Time(100, false),
                Step::Anger(160, 60),
                Step::Remove,
                Step::Time(200, false),
            ],
        ),
    ];
    for (name, steps) in sequences {
        let mut session = Session::new();
        session.state.player = Some(PLAYER);
        let native = session.native_entity("minecraft:bee");
        session.state.entities.insert(ENTITY, native);
        for step in steps {
            let (got, expected): (Packets, Packets) = match step {
                Step::Time(game_time, due) => {
                    let body = set_time(game_time);
                    let got = session.down(Phase::Game, source::SET_TIME, &body);
                    let time = (target::SET_TIME, body);
                    let expected = if due { vec![ended(), time] } else { vec![time] };
                    (got, expected)
                }
                Step::Anger(end, left) => (
                    session.down(
                        Phase::Game,
                        source::SET_ENTITY_DATA,
                        &anger(LONG, &encoded(&VarLong(end))),
                    ),
                    vec![(target::SET_ENTITY_DATA, anger(INT, &var_int(left)))],
                ),
                Step::Remove => {
                    let body = [var_int(1), var_int(ENTITY)].concat();
                    (
                        session.down(Phase::Game, source::REMOVE_ENTITIES, &body),
                        vec![(target::REMOVE_ENTITIES, body)],
                    )
                }
            };
            assert_eq!(got, expected, "{name}");
        }
        assert_eq!(session.counters(), counted(0, 0), "{name}");
    }
}
