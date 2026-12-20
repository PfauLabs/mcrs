use mcrs_minecraft_protocol_clientbound::packet_ids::v772::play_clientbound as target;
use mcrs_minecraft_protocol_clientbound::packet_ids::v773::play_clientbound as source;
use mcrs_minecraft_protocol_translation_core::Phase;

use crate::harness::{Session, counted, id, var_int};

const LIGHT: [u8; 3] = [7, 8, 9];
const SINGLE_VALUE: u8 = 0;
const EMPTY_COMPOUND: [u8; 2] = [0x0A, 0x00];

fn section(non_air: u16, state: u32, biome: i32) -> Vec<u8> {
    [
        non_air.to_be_bytes().to_vec(),
        vec![SINGLE_VALUE],
        var_int(i32::try_from(state).unwrap()),
        vec![SINGLE_VALUE],
        var_int(biome),
    ]
    .concat()
}

fn chunk(sections: &[Vec<u8>]) -> Vec<u8> {
    let data = sections.concat();
    [
        5i32.to_be_bytes().to_vec(),
        (-6i32).to_be_bytes().to_vec(),
        var_int(0),
        var_int(i32::try_from(data.len()).unwrap()),
        data,
        var_int(0),
        LIGHT.to_vec(),
    ]
    .concat()
}

#[test]
fn each_section_keeps_its_two_byte_count_and_maps_its_block_state() {
    let mut session = Session::new();
    let states = &session.hop.down.block_state;
    let (state, mapped) = (1..u32::from(u16::MAX))
        .find_map(|state| {
            let mapped = states.get(state)?;
            (mapped != state).then_some((state, mapped))
        })
        .unwrap();
    let body = chunk(&[section(4096, state, 3), section(0, 0, 5)]);
    let expected = chunk(&[section(4096, mapped, 3), section(0, 0, 5)]);
    let got = session.down(Phase::Game, source::LEVEL_CHUNK_WITH_LIGHT, &body);
    assert_eq!(got, [(target::LEVEL_CHUNK_WITH_LIGHT, expected)]);
}

fn block_entity(protocol: i32, key: &str) -> Vec<u8> {
    [
        5i64.to_be_bytes().to_vec(),
        var_int(id(protocol, "minecraft:block_entity_type", key)),
        EMPTY_COMPOUND.to_vec(),
    ]
    .concat()
}

#[test]
fn a_block_entity_update_takes_the_1_21_8_type_or_is_dropped() {
    let mut session = Session::new();
    let got = session.down(
        Phase::Game,
        source::BLOCK_ENTITY_DATA,
        &block_entity(773, "minecraft:decorated_pot"),
    );
    assert_eq!(
        got,
        [(
            target::BLOCK_ENTITY_DATA,
            block_entity(772, "minecraft:decorated_pot")
        )]
    );
    assert_eq!(session.counters(), counted(0, 0));
    let shelf = session.down(
        Phase::Game,
        source::BLOCK_ENTITY_DATA,
        &block_entity(773, "minecraft:shelf"),
    );
    assert_eq!(shelf, []);
    assert_eq!(session.counters(), counted(1, 0));
}
