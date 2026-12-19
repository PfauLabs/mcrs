use mcrs_minecraft_protocol_translation_core::Phase;
use mcrs_minecraft_protocol_translation_core::ids::v773::play_clientbound as target;
use mcrs_minecraft_protocol_translation_core::ids::v773::play_serverbound as older;
use mcrs_minecraft_protocol_translation_core::ids::v774::play_clientbound as source;
use mcrs_minecraft_protocol_translation_core::ids::v774::play_serverbound as newer;
use mcrs_minecraft_snbt::parse_tag;

use crate::harness::{Session, counted, encoded, id, var_int};

const CONTAINER: i32 = 1;
const MAP: i32 = 5;
const COLOUR: [u8; 4] = [0, 0x12, 0x34, 0x56];
const ABSENT: u8 = 0;
const TYPED: u8 = 1;
const UNTYPED: u8 = 0;
const TRIDENT: i32 = 5;
const SPEAR: i32 = 11;

fn item(protocol: i32, key: &str) -> i32 {
    id(protocol, "minecraft:item", key)
}

fn component(protocol: i32, key: &str) -> i32 {
    id(protocol, "minecraft:data_component_type", key)
}

fn stack(protocol: i32, key: &str, added: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut out = [
        var_int(1),
        var_int(item(protocol, key)),
        var_int(i32::try_from(added.len()).unwrap()),
        var_int(0),
    ]
    .concat();
    for (key, value) in added {
        out.extend(var_int(component(protocol, key)));
        out.extend_from_slice(value);
    }
    out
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

fn consumable(protocol: i32, animation: i32) -> Vec<u8> {
    [
        1.6f32.to_be_bytes().to_vec(),
        var_int(animation),
        var_int(
            id(
                protocol,
                "minecraft:sound_event",
                "minecraft:entity.generic.eat",
            ) + 1,
        ),
        vec![1],
        var_int(0),
    ]
    .concat()
}

#[test]
fn a_stack_takes_the_1_21_10_component_ids() {
    let added = [
        ("minecraft:map_id", var_int(MAP)),
        ("minecraft:dyed_color", COLOUR.to_vec()),
    ];
    let mut session = Session::new();
    let got = session.down(
        Phase::Game,
        source::CONTAINER_SET_SLOT,
        &slot(stack(774, "minecraft:filled_map", &added)),
    );
    assert_eq!(
        got,
        [(
            target::CONTAINER_SET_SLOT,
            slot(stack(773, "minecraft:filled_map", &added))
        )]
    );
    let creative = |protocol| {
        [
            7i16.to_be_bytes().to_vec(),
            stack(protocol, "minecraft:filled_map", &added),
        ]
        .concat()
    };
    let got = session.up(Phase::Game, older::SET_CREATIVE_MODE_SLOT, &creative(773));
    assert_eq!(got, [(newer::SET_CREATIVE_MODE_SLOT, creative(774))]);
    assert_eq!(session.counters(), counted(0, 0));
}

#[test]
fn a_stack_loses_source_only_components_and_maps_its_animation() {
    let cases: [(&str, Vec<(&str, Vec<u8>)>, Vec<(&str, Vec<u8>)>, u64); 3] = [
        (
            "the spear animation becomes the trident animation of 1.21.10",
            vec![("minecraft:consumable", consumable(774, SPEAR))],
            vec![("minecraft:consumable", consumable(773, TRIDENT))],
            0,
        ),
        (
            "the trident animation keeps its id",
            vec![("minecraft:consumable", consumable(774, TRIDENT))],
            vec![("minecraft:consumable", consumable(773, TRIDENT))],
            0,
        ),
        (
            "an added source-only component is removed with a count",
            vec![
                ("minecraft:map_id", var_int(MAP)),
                (
                    "minecraft:minimum_attack_charge",
                    0.5f32.to_be_bytes().to_vec(),
                ),
            ],
            vec![("minecraft:map_id", var_int(MAP))],
            1,
        ),
    ];
    for (name, input, expected, degraded) in cases {
        let mut session = Session::new();
        let got = session.down(
            Phase::Game,
            source::CONTAINER_SET_SLOT,
            &slot(stack(774, "minecraft:stone", &input)),
        );
        assert_eq!(
            got,
            [(
                target::CONTAINER_SET_SLOT,
                slot(stack(773, "minecraft:stone", &expected))
            )],
            "{name}"
        );
        assert_eq!(session.counters(), counted(0, degraded), "{name}");
    }
}

fn nbt(snbt: &str) -> Vec<u8> {
    encoded(&parse_tag(snbt).unwrap())
}

fn predicate_type(protocol: i32, key: &str) -> i32 {
    id(protocol, "minecraft:data_component_predicate_type", key)
}

fn can_break(entries: &[Vec<u8>]) -> Vec<u8> {
    [
        var_int(1),
        vec![ABSENT, ABSENT, ABSENT],
        var_int(0),
        var_int(i32::try_from(entries.len()).unwrap()),
        entries.concat(),
    ]
    .concat()
}

fn damage(protocol: i32) -> Vec<u8> {
    [
        var_int(predicate_type(protocol, "minecraft:damage")),
        nbt("{durability: 1}"),
    ]
    .concat()
}

fn any_name(protocol: i32) -> Vec<u8> {
    [
        vec![UNTYPED],
        var_int(component(protocol, "minecraft:custom_name")),
        nbt("{}"),
    ]
    .concat()
}

#[test]
fn a_block_predicate_loses_its_booleans() {
    let breaks = |protocol, entries: &[Vec<u8>]| {
        stack(
            protocol,
            "minecraft:stone",
            &[("minecraft:can_break", can_break(entries))],
        )
    };
    let typed = [vec![TYPED], damage(774)].concat();
    let cases: [(&str, Vec<u8>, Vec<u8>, u64); 3] = [
        (
            "a predicate type loses its boolean",
            breaks(774, std::slice::from_ref(&typed)),
            breaks(773, &[damage(773)]),
            0,
        ),
        (
            "a check of any value of a component is removed with a count",
            breaks(774, &[any_name(774), typed.clone()]),
            breaks(773, &[damage(773)]),
            1,
        ),
        (
            "a map of only checks of any value becomes empty",
            breaks(774, &[any_name(774)]),
            breaks(773, &[]),
            1,
        ),
    ];
    for (name, input, expected, degraded) in cases {
        let mut session = Session::new();
        let got = session.down(Phase::Game, source::CONTAINER_SET_SLOT, &slot(input));
        assert_eq!(
            got,
            [(target::CONTAINER_SET_SLOT, slot(expected))],
            "{name}"
        );
        assert_eq!(session.counters(), counted(0, degraded), "{name}");
    }
    let creative = |stack: Vec<u8>| [7i16.to_be_bytes().to_vec(), stack].concat();
    let mut session = Session::new();
    let got = session.up(
        Phase::Game,
        older::SET_CREATIVE_MODE_SLOT,
        &creative(breaks(773, &[damage(773)])),
    );
    assert_eq!(
        got,
        [(
            newer::SET_CREATIVE_MODE_SLOT,
            creative(breaks(774, &[typed]))
        )]
    );
    assert_eq!(session.counters(), counted(0, 0));
}
