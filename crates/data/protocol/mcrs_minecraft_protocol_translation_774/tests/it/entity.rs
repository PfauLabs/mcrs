use mcrs_minecraft_protocol_clientbound::packet_ids::v774::play_clientbound as target;
use mcrs_minecraft_protocol_clientbound::packet_ids::v775::play_clientbound as source;
use mcrs_minecraft_protocol_translation_core::Phase;

use crate::harness::{Session, counted, var_int};

const ENTITY: i32 = 9;
const PLAYER: i32 = 4;
const END: u8 = 0xFF;
const BOOLEAN: i32 = 8;
const BYTE: i32 = 0;
const COW_VARIANT: i32 = 23;
const COW_VARIANT_1_21_11: i32 = 22;
const COW_SOUND_VARIANT: i32 = 24;
const WOLF_VARIANT: i32 = 25;
const WOLF_VARIANT_1_21_11: i32 = 23;

fn entry(index: u8, serializer: i32, value: &[u8]) -> Vec<u8> {
    [vec![index], var_int(serializer), value.to_vec()].concat()
}

fn data(entity: i32, entries: &[Vec<u8>]) -> Vec<u8> {
    [var_int(entity), entries.concat(), vec![END]].concat()
}

#[test]
fn entity_data_moves_its_serializers_and_removes_source_only_indices() {
    let cases: [(&str, Option<&str>, Vec<u8>, Option<Vec<u8>>, u64); 5] = [
        (
            "an ageable mob loses the age lock and its sound variant, and its later indices move",
            Some("minecraft:cow"),
            data(
                ENTITY,
                &[
                    entry(16, BOOLEAN, &[1]),
                    entry(17, BOOLEAN, &[0]),
                    entry(18, COW_VARIANT, &var_int(2)),
                    entry(19, COW_SOUND_VARIANT, &var_int(1)),
                ],
            ),
            Some(data(
                ENTITY,
                &[
                    entry(16, BOOLEAN, &[1]),
                    entry(17, COW_VARIANT_1_21_11, &var_int(2)),
                ],
            )),
            0,
        ),
        (
            "a mob that is not ageable keeps its indices and maps its serializers",
            Some("minecraft:zombie"),
            data(ENTITY, &[entry(18, WOLF_VARIANT, &var_int(3))]),
            Some(data(
                ENTITY,
                &[entry(18, WOLF_VARIANT_1_21_11, &var_int(3))],
            )),
            0,
        ),
        (
            "a packet with only removed indices is dropped",
            Some("minecraft:villager"),
            data(
                ENTITY,
                &[entry(17, BOOLEAN, &[1]), entry(20, BOOLEAN, &[1])],
            ),
            None,
            1,
        ),
        (
            "an entity of an unknown type with a high index is dropped",
            None,
            data(ENTITY, &[entry(17, BYTE, &[1])]),
            None,
            1,
        ),
        (
            "an entity of an unknown type keeps its low indices",
            None,
            data(ENTITY, &[entry(0, BYTE, &[1])]),
            Some(data(ENTITY, &[entry(0, BYTE, &[1])])),
            0,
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
