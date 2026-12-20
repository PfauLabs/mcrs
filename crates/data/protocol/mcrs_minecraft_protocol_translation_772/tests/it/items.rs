use mcrs_minecraft_protocol_clientbound::packet_ids::v772::play_clientbound as target;
use mcrs_minecraft_protocol_clientbound::packet_ids::v773::play_clientbound as source;
use mcrs_minecraft_protocol_serverbound::packet_ids::v772::play_serverbound as older;
use mcrs_minecraft_protocol_serverbound::packet_ids::v773::play_serverbound as newer;
use mcrs_minecraft_protocol_translation_core::Phase;
use mcrs_minecraft_snbt::parse_tag;

use crate::harness::{Session, counted, encoded, id, var_int};

const CONTAINER: i32 = 1;
const UUID: [u8; 16] = [7; 16];
const NAME: &str = "Steve";
const FULL: u8 = 1;
const PRESENT: u8 = 1;
const NO_PROPERTIES: i32 = 0;
const ABSENT_SKIN: [u8; 4] = [0; 4];
const EMPTY_COMPOUND: [u8; 2] = [0x0A, 0x00];
const ENTITY: i32 = 9;
const MAINHAND: u8 = 0;

fn stack(protocol: i32, item: &str, key: &str, value: &[u8]) -> Vec<u8> {
    [
        var_int(1),
        var_int(id(protocol, "minecraft:item", item)),
        var_int(1),
        var_int(0),
        var_int(id(protocol, "minecraft:data_component_type", key)),
        value.to_vec(),
    ]
    .concat()
}

fn slot(stack: Vec<u8>) -> Vec<u8> {
    [
        var_int(CONTAINER),
        var_int(0),
        7i16.to_be_bytes().to_vec(),
        stack,
    ]
    .concat()
}

fn creative(stack: Vec<u8>) -> Vec<u8> {
    [7i16.to_be_bytes().to_vec(), stack].concat()
}

#[test]
fn a_profile_and_typed_entity_data_take_the_1_21_8_forms() {
    let profile_773 = [
        vec![FULL],
        UUID.to_vec(),
        encoded(&NAME),
        var_int(NO_PROPERTIES),
        ABSENT_SKIN.to_vec(),
    ]
    .concat();
    let profile_772 = [
        vec![PRESENT],
        encoded(&NAME),
        vec![PRESENT],
        UUID.to_vec(),
        var_int(NO_PROPERTIES),
    ]
    .concat();
    let entity_773 = [
        var_int(id(773, "minecraft:entity_type", "minecraft:armor_stand")),
        EMPTY_COMPOUND.to_vec(),
    ]
    .concat();
    let entity_772 = encoded(&parse_tag("{id:\"minecraft:armor_stand\"}").unwrap());
    let occupant_ticks = [var_int(5), var_int(10)].concat();
    let bees_773 = [
        var_int(1),
        var_int(id(773, "minecraft:entity_type", "minecraft:bee")),
        EMPTY_COMPOUND.to_vec(),
        occupant_ticks.clone(),
    ]
    .concat();
    let bees_772 = [
        var_int(1),
        encoded(&parse_tag("{id:\"minecraft:bee\"}").unwrap()),
        occupant_ticks,
    ]
    .concat();
    let cases = [
        (
            "minecraft:player_head",
            "minecraft:profile",
            profile_773,
            profile_772,
        ),
        (
            "minecraft:armor_stand",
            "minecraft:entity_data",
            entity_773,
            entity_772,
        ),
        ("minecraft:beehive", "minecraft:bees", bees_773, bees_772),
    ];
    for (item, key, newer_value, older_value) in cases {
        let mut session = Session::new();
        let got = session.down(
            Phase::Game,
            source::CONTAINER_SET_SLOT,
            &slot(stack(773, item, key, &newer_value)),
        );
        assert_eq!(
            got,
            [(
                target::CONTAINER_SET_SLOT,
                slot(stack(772, item, key, &older_value))
            )],
            "{key}"
        );
        let got = session.up(
            Phase::Game,
            older::SET_CREATIVE_MODE_SLOT,
            &creative(stack(772, item, key, &older_value)),
        );
        assert_eq!(
            got,
            [(
                newer::SET_CREATIVE_MODE_SLOT,
                creative(stack(773, item, key, &newer_value))
            )],
            "{key}"
        );
        assert_eq!(session.counters(), counted(0, 0), "{key}");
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

#[test]
fn the_equipment_of_an_entity_takes_the_1_21_8_item_ids() {
    let mut session = Session::new();
    let got = session.down(Phase::Game, source::SET_EQUIPMENT, &equipment(773));
    assert_eq!(got, [(target::SET_EQUIPMENT, equipment(772))]);
    assert_eq!(session.counters(), counted(0, 0));
}
