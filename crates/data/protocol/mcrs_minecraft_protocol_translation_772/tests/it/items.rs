use mcrs_minecraft_protocol_clientbound::packet_ids::v772::play_clientbound as target;
use mcrs_minecraft_protocol_clientbound::packet_ids::v773::play_clientbound as source;
use mcrs_minecraft_protocol_serverbound::packet_ids::v772::play_serverbound as older;
use mcrs_minecraft_protocol_serverbound::packet_ids::v773::play_serverbound as newer;
use mcrs_minecraft_protocol_translation_core::{Counters, Phase};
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

fn pruned(count: u64) -> Counters {
    Counters {
        pruned: count,
        ..Counters::default()
    }
}

fn locked(bees: &str) -> String {
    format!("{{components:{{\"minecraft:bees\":[{bees}]}}}}")
}

fn stand(bees: &str) -> String {
    format!(
        "{{id:\"minecraft:armor_stand\",equipment:{{head:{{id:\"minecraft:beehive\",count:1,components:{{\"minecraft:bees\":[{bees}]}}}}}}}}"
    )
}

fn held(bees: &str) -> String {
    format!(
        "{{components:{{\"minecraft:entity_data\":{}}}}}",
        stand(bees)
    )
}

fn carried(bees: &str) -> String {
    locked(&format!(
        "{{entity_data:{},ticks_in_hive:5,min_ticks_in_hive:10}}",
        stand(bees)
    ))
}

#[test]
fn a_bee_with_no_entity_id_leaves_the_nbt_going_up() {
    const TYPED: &str = "{entity_data:{id:\"minecraft:bee\"},ticks_in_hive:5,min_ticks_in_hive:10}";
    const NO_DATA: &str = "{ticks_in_hive:5,min_ticks_in_hive:10}";
    const NO_ID: &str = "{entity_data:{Health:1},ticks_in_hive:5,min_ticks_in_hive:10}";
    let named = |bees: &str| {
        format!(
            "{{text:\"a\",hover_event:{{action:\"show_item\",id:\"minecraft:beehive\",components:{{\"minecraft:bees\":[{bees}]}}}}}}"
        )
    };
    let mixed = format!("{NO_DATA},{TYPED},{NO_ID}");
    let nbt = |text: &str| encoded(&parse_tag(text).unwrap());
    let cases = [
        (
            "a lock",
            "minecraft:chest",
            "minecraft:lock",
            locked(&mixed),
            locked(TYPED),
        ),
        (
            "a hover",
            "minecraft:stone",
            "minecraft:custom_name",
            named(&mixed),
            named(TYPED),
        ),
        (
            "entity data in a lock",
            "minecraft:chest",
            "minecraft:lock",
            held(&mixed),
            held(TYPED),
        ),
        (
            "the data of a bee in a lock",
            "minecraft:chest",
            "minecraft:lock",
            carried(&mixed),
            carried(TYPED),
        ),
    ];
    for (case, item, key, sent, expected) in cases {
        let mut session = Session::new();
        let got = session.up(
            Phase::Game,
            older::SET_CREATIVE_MODE_SLOT,
            &creative(stack(772, item, key, &nbt(&sent))),
        );
        assert_eq!(
            got,
            [(
                newer::SET_CREATIVE_MODE_SLOT,
                creative(stack(773, item, key, &nbt(&expected)))
            )],
            "{case}"
        );
        assert_eq!(session.counters(), pruned(2), "{case}");
    }

    let typed = |protocol| {
        var_int(id(
            protocol,
            "minecraft:entity_type",
            "minecraft:armor_stand",
        ))
    };
    let compound = |bees: &str| {
        let equipment = stand(bees);
        nbt(&equipment.replacen("id:\"minecraft:armor_stand\",", "", 1))
    };
    let mut session = Session::new();
    let got = session.up(
        Phase::Game,
        older::SET_CREATIVE_MODE_SLOT,
        &creative(stack(
            772,
            "minecraft:armor_stand",
            "minecraft:entity_data",
            &nbt(&stand(&mixed)),
        )),
    );
    assert_eq!(
        got,
        [(
            newer::SET_CREATIVE_MODE_SLOT,
            creative(stack(
                773,
                "minecraft:armor_stand",
                "minecraft:entity_data",
                &[typed(773), compound(TYPED)].concat()
            ))
        )],
        "a stack in entity data"
    );
    assert_eq!(session.counters(), pruned(2), "a stack in entity data");
}
