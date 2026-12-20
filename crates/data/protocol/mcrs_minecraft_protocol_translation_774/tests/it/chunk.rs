use mcrs_minecraft_protocol::VarLong;
use mcrs_minecraft_protocol_clientbound::packet_ids::v774::play_clientbound as target;
use mcrs_minecraft_protocol_clientbound::packet_ids::v775::play_clientbound as source;
use mcrs_minecraft_protocol_translation_core::Phase;
use mcrs_minecraft_snbt::parse_tag;

use crate::harness::{Session, encoded, id, var_int};

const NON_AIR: [u8; 2] = [0, 1];
const FLUIDS: [u8; 2] = [0, 1];
const BITS: u8 = 4;
const SINGLE_BIOME: [u8; 2] = [0, 0];
const LIGHT: [u8; 3] = [7, 8, 9];
const BLOCK_DESTROYED: i32 = 2001;
const DOOR_SOUND: i32 = 1011;

pub(crate) fn changed_state(session: &Session) -> (u32, u32) {
    let states = &session.hop.down.block_state;
    (1..)
        .find_map(|state| {
            states
                .get(state)
                .filter(|mapped| *mapped != state)
                .map(|mapped| (state, mapped))
        })
        .unwrap()
}

fn changed_block(session: &Session) -> (i32, i32) {
    let blocks = &session.hop.down.block;
    (1..)
        .find_map(|block| {
            blocks
                .get(block)
                .filter(|mapped| *mapped != block)
                .map(|mapped| (block, mapped))
        })
        .map(|(block, mapped)| {
            (
                i32::try_from(block).unwrap(),
                i32::try_from(mapped).unwrap(),
            )
        })
        .unwrap()
}

fn falling_block(protocol: i32, state: i32) -> Vec<u8> {
    [
        var_int(9),
        [0xab; 16].to_vec(),
        var_int(id(
            protocol,
            "minecraft:entity_type",
            "minecraft:falling_block",
        )),
        [0; 24].to_vec(),
        vec![0, 0, 0, 0],
        var_int(state),
    ]
    .concat()
}

fn section(counts: &[u8], palette: [u32; 2]) -> Vec<u8> {
    let mut out = counts.to_vec();
    out.push(BITS);
    out.extend(var_int(2));
    for state in palette {
        out.extend(var_int(i32::try_from(state).unwrap()));
    }
    for cell in 0u64..256 {
        out.extend((cell & 1).to_be_bytes());
    }
    out.extend(SINGLE_BIOME);
    out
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

fn position() -> [u8; 8] {
    ((3i64 << 38) | (4i64 << 12) | 5).to_be_bytes()
}

#[test]
fn a_section_loses_its_second_count_and_maps_its_states() {
    let mut session = Session::new();
    let (from, to) = changed_state(&session);
    let counts = [NON_AIR, FLUIDS].concat();
    let input = chunk(&[section(&counts, [0, from]), section(&counts, [from, 0])]);
    let expected = chunk(&[section(&NON_AIR, [0, to]), section(&NON_AIR, [to, 0])]);
    let got = session.down(Phase::Game, source::LEVEL_CHUNK_WITH_LIGHT, &input);
    assert_eq!(got, [(target::LEVEL_CHUNK_WITH_LIGHT, expected)]);
}

#[test]
fn block_updates_map_their_states() {
    let session = Session::new();
    let (from, to) = changed_state(&session);
    let from = i32::try_from(from).unwrap();
    let to = i32::try_from(to).unwrap();
    let (block_from, block_to) = changed_block(&session);
    let block_event = |block: i32| [position().to_vec(), vec![1, 2], var_int(block)].concat();
    let level_event = |event: i32, data: i32| {
        [
            event.to_be_bytes().to_vec(),
            position().to_vec(),
            data.to_be_bytes().to_vec(),
            vec![0],
        ]
        .concat()
    };
    let cases = [
        (
            "a block update maps its state",
            source::BLOCK_UPDATE,
            [position().to_vec(), var_int(from)].concat(),
            target::BLOCK_UPDATE,
            [position().to_vec(), var_int(to)].concat(),
        ),
        (
            "a section update maps each state",
            source::SECTION_BLOCKS_UPDATE,
            [
                7i64.to_be_bytes().to_vec(),
                var_int(1),
                encoded_update(from),
            ]
            .concat(),
            target::SECTION_BLOCKS_UPDATE,
            [7i64.to_be_bytes().to_vec(), var_int(1), encoded_update(to)].concat(),
        ),
        (
            "a destroyed block maps the state of its data",
            source::LEVEL_EVENT,
            level_event(BLOCK_DESTROYED, from),
            target::LEVEL_EVENT,
            level_event(BLOCK_DESTROYED, to),
        ),
        (
            "another level event keeps its data",
            source::LEVEL_EVENT,
            level_event(DOOR_SOUND, from),
            target::LEVEL_EVENT,
            level_event(DOOR_SOUND, from),
        ),
        (
            "a falling block maps its entity type and the state of its data",
            source::ADD_ENTITY,
            falling_block(775, from),
            target::ADD_ENTITY,
            falling_block(774, to),
        ),
        (
            "a block event maps its block",
            source::BLOCK_EVENT,
            block_event(block_from),
            target::BLOCK_EVENT,
            block_event(block_to),
        ),
    ];
    for (name, source_id, body, target_id, expected) in cases {
        let mut session = Session::new();
        let got = session.down(Phase::Game, source_id, &body);
        assert_eq!(got, [(target_id, expected)], "{name}");
    }
}

fn encoded_update(state: i32) -> Vec<u8> {
    encoded(&VarLong((i64::from(state) << 12) | 0x123))
}

fn block_entity_nbt(snbt: &str) -> Vec<u8> {
    encoded(&parse_tag(snbt).unwrap())
}

fn chunk_with_entity(nbt: &[u8]) -> Vec<u8> {
    [
        5i32.to_be_bytes().to_vec(),
        (-6i32).to_be_bytes().to_vec(),
        var_int(0),
        var_int(0),
        var_int(1),
        vec![0x35, 0, 64],
        var_int(id(
            775,
            "minecraft:block_entity_type",
            "minecraft:decorated_pot",
        )),
        nbt.to_vec(),
        LIGHT.to_vec(),
    ]
    .concat()
}

#[test]
fn block_entities_map_source_only_keys_by_value() {
    let pot = |item: &str, components: &str| {
        block_entity_nbt(&format!(
            r#"{{id: "minecraft:decorated_pot", item: {{id: "{item}", count: 1, components: {{{components}}}}}}}"#
        ))
    };
    let sign = |item: &str, instrument: &str| {
        block_entity_nbt(&format!(
            r#"{{front_text: {{messages: [{{text: "a", hover_event: {{action: "show_item", id: "{item}"}}}}]}}, state: {{Name: "minecraft:note_block", Properties: {{instrument: "{instrument}"}}}}, sound: "minecraft:entity.baby_cat.ambient", other: "minecraft:pause_mob_growth_x"}}"#
        ))
    };
    let data = |nbt: Vec<u8>| {
        [
            position().to_vec(),
            var_int(id(775, "minecraft:block_entity_type", "minecraft:sign")),
            nbt,
        ]
        .concat()
    };
    let cases = [
        (
            "the item of a pot takes its substitute and loses a source-only component",
            source::LEVEL_CHUNK_WITH_LIGHT,
            chunk_with_entity(&pot(
                "minecraft:golden_dandelion",
                r#""minecraft:dye": "red", "minecraft:map_id": 3"#,
            )),
            target::LEVEL_CHUNK_WITH_LIGHT,
            chunk_with_entity(&pot("minecraft:dandelion", r#""minecraft:map_id": 3"#)),
            1,
        ),
        (
            "the removed dye type of a dye counts",
            source::LEVEL_CHUNK_WITH_LIGHT,
            chunk_with_entity(&pot("minecraft:red_dye", r#""!minecraft:dye": {}"#)),
            target::LEVEL_CHUNK_WITH_LIGHT,
            chunk_with_entity(&pot("minecraft:red_dye", "")),
            1,
        ),
        (
            "a block entity update maps a text, a block state and a sound by value",
            source::BLOCK_ENTITY_DATA,
            data(sign("minecraft:golden_dandelion", "trumpet")),
            target::BLOCK_ENTITY_DATA,
            data(block_entity_nbt(
                r#"{front_text: {messages: [{text: "a", hover_event: {action: "show_item", id: "minecraft:dandelion"}}]}, state: {Name: "minecraft:note_block", Properties: {instrument: "harp"}}, sound: "minecraft:entity.cat.ambient", other: "minecraft:pause_mob_growth_x"}"#,
            )),
            0,
        ),
    ];
    for (name, source_id, body, target_id, expected, degraded) in cases {
        let mut session = Session::new();
        let got = session.down(Phase::Game, source_id, &body);
        assert_eq!(got, [(target_id, expected)], "{name}");
        assert_eq!(session.counters().degraded, degraded, "{name}");
    }
}
