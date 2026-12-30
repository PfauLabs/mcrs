use mcrs_minecraft_protocol_clientbound::packet_ids::v773::play_clientbound as target;
use mcrs_minecraft_protocol_clientbound::packet_ids::v774::play_clientbound as source;
use mcrs_minecraft_protocol_serverbound::packet_ids::v773::play_serverbound as older;
use mcrs_minecraft_protocol_serverbound::packet_ids::v774::play_serverbound as newer;
use mcrs_minecraft_protocol_translation_core::Phase;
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

fn spawner(protocol: i32, entity: &str) -> (&'static str, Vec<u8>) {
    let kind = id(
        protocol,
        "minecraft:block_entity_type",
        "minecraft:mob_spawner",
    );
    let data = nbt(&format!("{{SpawnData:{{entity:{{id:\"{entity}\"}}}}}}"));
    (
        "minecraft:block_entity_data",
        [var_int(kind), data].concat(),
    )
}

fn occupant(protocol: i32, passenger: &str) -> Vec<u8> {
    let kind = id(protocol, "minecraft:entity_type", "minecraft:bee");
    let data = nbt(&format!("{{Passengers:[{{id:\"{passenger}\"}}]}}"));
    [var_int(kind), data].concat()
}

fn entity_data(protocol: i32, passenger: &str) -> (&'static str, Vec<u8>) {
    ("minecraft:entity_data", occupant(protocol, passenger))
}

fn bees(protocol: i32, passenger: &str) -> (&'static str, Vec<u8>) {
    let bee = [occupant(protocol, passenger), var_int(10), var_int(20)].concat();
    ("minecraft:bees", [var_int(1), bee].concat())
}

#[test]
fn a_stack_loses_source_only_components_and_maps_its_animation() {
    let cases: [(&str, Vec<(&str, Vec<u8>)>, Vec<(&str, Vec<u8>)>, u64); 6] = [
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
        (
            "the entity of a spawner takes its substitute",
            vec![spawner(774, "minecraft:nautilus")],
            vec![spawner(773, "minecraft:squid")],
            0,
        ),
        (
            "a passenger of entity data takes its substitute",
            vec![entity_data(774, "minecraft:nautilus")],
            vec![entity_data(773, "minecraft:squid")],
            0,
        ),
        (
            "a passenger of a bee takes its substitute",
            vec![bees(774, "minecraft:nautilus")],
            vec![bees(773, "minecraft:squid")],
            0,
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

const BAD_LOCK: &str = "{items:5}";

type Components = Vec<(&'static str, Vec<u8>)>;

fn lock(snbt: &str) -> (&'static str, Vec<u8>) {
    ("minecraft:lock", nbt(snbt))
}

fn size(value: i32) -> (&'static str, Vec<u8>) {
    ("minecraft:max_stack_size", var_int(value))
}

fn nested(protocol: i32, components: &[(&str, Vec<u8>)]) -> (&'static str, Vec<u8>) {
    let inner = stack(protocol, "minecraft:stone", components);
    ("minecraft:container", [var_int(1), inner].concat())
}

fn exact(protocol: i32, components: &[(&str, Vec<u8>)]) -> (&'static str, Vec<u8>) {
    let mut predicate = [
        var_int(1),
        vec![ABSENT, ABSENT, ABSENT],
        var_int(i32::try_from(components.len()).unwrap()),
    ]
    .concat();
    for (key, value) in components {
        predicate.extend(var_int(component(protocol, key)));
        predicate.extend_from_slice(value);
    }
    predicate.extend(var_int(0));
    ("minecraft:can_break", predicate)
}

type LockCase = (&'static str, fn() -> Components, fn() -> Components, u64);

const LOCK_CASES: [LockCase; 12] = [
    (
        "an item takes its substitute",
        || vec![lock("{items:\"minecraft:nautilus_spawn_egg\"}")],
        || vec![lock("{items:\"minecraft:squid_spawn_egg\"}")],
        0,
    ),
    (
        "two items with one substitute stay two entries",
        || {
            vec![lock(
                "{items:[\"minecraft:nautilus_spawn_egg\",\"minecraft:zombie_nautilus_spawn_egg\"]}",
            )]
        },
        || {
            vec![lock(
                "{items:[\"minecraft:squid_spawn_egg\",\"minecraft:squid_spawn_egg\"]}",
            )]
        },
        0,
    ),
    (
        "a tag name stays",
        || vec![lock("{items:\"#minecraft:planks\"}")],
        || vec![lock("{items:\"#minecraft:planks\"}")],
        0,
    ),
    (
        "a source-only component type leaves the components",
        || {
            vec![lock(
                "{components:{\"minecraft:minimum_attack_charge\":0.5f,\"minecraft:max_stack_size\":16}}",
            )]
        },
        || vec![lock("{components:{\"minecraft:max_stack_size\":16}}")],
        1,
    ),
    (
        "a check of any value leaves the predicates",
        || {
            vec![lock(
                "{predicates:{\"minecraft:custom_name\":{},\"minecraft:damage\":{durability:1}}}",
            )]
        },
        || vec![lock("{predicates:{\"minecraft:damage\":{durability:1}}}")],
        1,
    ),
    (
        "a predicate key that is no name leaves the predicates",
        || {
            vec![lock(
                "{items:\"minecraft:stick\",predicates:{\"BAD KEY\":{},\"minecraft:damage\":{durability:1}}}",
            )]
        },
        || {
            vec![lock(
                "{items:\"minecraft:stick\",predicates:{\"minecraft:damage\":{durability:1}}}",
            )]
        },
        1,
    ),
    (
        "the animation of a consumable takes the 1.21.10 name",
        || {
            vec![lock(
                "{components:{\"minecraft:consumable\":{animation:\"trident\",sound:\"minecraft:entity.generic.eat\"}}}",
            )]
        },
        || {
            vec![lock(
                "{components:{\"minecraft:consumable\":{animation:\"spear\",sound:\"minecraft:entity.generic.eat\"}}}",
            )]
        },
        0,
    ),
    (
        "a lock that is no item predicate leaves the stack",
        || vec![lock(BAD_LOCK), size(16)],
        || vec![size(16)],
        1,
    ),
    (
        "an inner lock goes before the lock that holds it",
        || vec![lock("{count:2,components:{\"minecraft:lock\":{items:5}}}")],
        || vec![lock("{count:2,components:{}}")],
        1,
    ),
    (
        "a lock of a nested stack leaves the nested stack",
        || vec![nested(774, &[lock(BAD_LOCK), size(8)])],
        || vec![nested(773, &[size(8)])],
        1,
    ),
    (
        "a lock in an exact component list leaves the list",
        || vec![exact(774, &[lock(BAD_LOCK), size(8)])],
        || vec![exact(773, &[size(8)])],
        1,
    ),
    (
        "a source-only type leaves an exact component list",
        || {
            vec![exact(
                774,
                &[
                    (
                        "minecraft:minimum_attack_charge",
                        0.5f32.to_be_bytes().to_vec(),
                    ),
                    size(8),
                ],
            )]
        },
        || vec![exact(773, &[size(8)])],
        1,
    ),
];

#[test]
fn a_lock_takes_the_1_21_10_keys_or_leaves_its_holder() {
    for (name, input, expected, degraded) in LOCK_CASES {
        let mut session = Session::new();
        let got = session.down(
            Phase::Game,
            source::CONTAINER_SET_SLOT,
            &slot(stack(774, "minecraft:chest", &input())),
        );
        assert_eq!(
            got,
            [(
                target::CONTAINER_SET_SLOT,
                slot(stack(773, "minecraft:chest", &expected()))
            )],
            "{name}"
        );
        assert_eq!(session.counters(), counted(0, degraded), "{name}");
    }
}

#[test]
fn a_lock_from_the_client_takes_the_1_21_11_animation_name() {
    let creative = |protocol, snbt: &str| {
        [
            7i16.to_be_bytes().to_vec(),
            stack(protocol, "minecraft:chest", &[lock(snbt)]),
        ]
        .concat()
    };
    let cases = [
        (
            "{components:{\"minecraft:consumable\":{animation:\"spear\",sound:\"minecraft:entity.generic.eat\"}}}",
            "{components:{\"minecraft:consumable\":{animation:\"trident\",sound:\"minecraft:entity.generic.eat\"}}}",
        ),
        (
            "{items:\"minecraft:squid_spawn_egg\"}",
            "{items:\"minecraft:squid_spawn_egg\"}",
        ),
    ];
    for (older_lock, newer_lock) in cases {
        let mut session = Session::new();
        let got = session.up(
            Phase::Game,
            older::SET_CREATIVE_MODE_SLOT,
            &creative(773, older_lock),
        );
        assert_eq!(
            got,
            [(newer::SET_CREATIVE_MODE_SLOT, creative(774, newer_lock))],
            "{older_lock}"
        );
        assert_eq!(session.counters(), counted(0, 0), "{older_lock}");
    }
}

#[test]
fn a_lock_takes_the_1_21_10_keys_in_each_packet_of_a_stack() {
    let locked = |protocol, item: &str| {
        stack(
            protocol,
            "minecraft:chest",
            &[lock(&format!("{{items:\"minecraft:{item}\"}}"))],
        )
    };
    let newer = || locked(774, "nautilus_spawn_egg");
    let older = || locked(773, "squid_spawn_egg");
    let content = |stack: Vec<u8>| {
        [
            var_int(CONTAINER),
            var_int(3),
            var_int(1),
            stack.clone(),
            stack,
        ]
        .concat()
    };
    let equipment = |stack: Vec<u8>| [var_int(9), vec![0], stack].concat();
    let inventory = |stack: Vec<u8>| [var_int(4), stack].concat();
    let cases: [(i32, Vec<u8>, i32, Vec<u8>); 5] = [
        (
            source::CONTAINER_SET_SLOT,
            slot(newer()),
            target::CONTAINER_SET_SLOT,
            slot(older()),
        ),
        (
            source::CONTAINER_SET_CONTENT,
            content(newer()),
            target::CONTAINER_SET_CONTENT,
            content(older()),
        ),
        (
            source::SET_CURSOR_ITEM,
            newer(),
            target::SET_CURSOR_ITEM,
            older(),
        ),
        (
            source::SET_PLAYER_INVENTORY,
            inventory(newer()),
            target::SET_PLAYER_INVENTORY,
            inventory(older()),
        ),
        (
            source::SET_EQUIPMENT,
            equipment(newer()),
            target::SET_EQUIPMENT,
            equipment(older()),
        ),
    ];
    for (source_id, body, target_id, expected) in cases {
        let mut session = Session::new();
        let got = session.down(Phase::Game, source_id, &body);
        assert_eq!(got, [(target_id, expected)], "{source_id}");
        assert_eq!(session.counters(), counted(0, 0), "{source_id}");
    }
}

#[test]
fn an_animation_in_nbt_of_a_creative_stack_goes_up_as_the_trident() {
    let named = |animation: &str| {
        let text = format!(
            r#"{{text:"t",hover_event:{{action:"show_item",id:"minecraft:apple",
                components:{{"minecraft:consumable":{{animation:"{animation}"}}}}}}}}"#
        );
        encoded(&parse_tag(&text).unwrap())
    };
    let carried = |protocol: i32, animation: &str| {
        let data = format!(
            r#"{{Item:{{id:"minecraft:apple",
                components:{{"minecraft:consumable":{{animation:"{animation}"}}}}}}}}"#
        );
        let pig = var_int(id(protocol, "minecraft:entity_type", "minecraft:pig"));
        [pig, encoded(&parse_tag(&data).unwrap())].concat()
    };
    let creative = |protocol: i32, key: &str, value: Vec<u8>| {
        let held = stack(protocol, "minecraft:apple", &[(key, value)]);
        [36i16.to_be_bytes().to_vec(), held].concat()
    };
    let table = [
        (
            "a hover in a text",
            "minecraft:custom_name",
            named("spear"),
            named("trident"),
        ),
        (
            "a stack in entity data",
            "minecraft:entity_data",
            carried(773, "spear"),
            carried(774, "trident"),
        ),
    ];
    for (case, key, source, target) in table {
        let got = Session::new().up(
            Phase::Game,
            older::SET_CREATIVE_MODE_SLOT,
            &creative(773, key, source),
        );
        assert_eq!(
            got,
            [(newer::SET_CREATIVE_MODE_SLOT, creative(774, key, target))],
            "{case}"
        );
    }
}
