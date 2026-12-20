use mcrs_minecraft_protocol_translation_772::down;
use mcrs_minecraft_protocol_translation_core::ids::v772::play_clientbound as target;
use mcrs_minecraft_protocol_translation_core::ids::v772::play_serverbound as older;
use mcrs_minecraft_protocol_translation_core::ids::v773::play_clientbound as source;
use mcrs_minecraft_protocol_translation_core::ids::v773::play_serverbound as newer;
use mcrs_minecraft_protocol_translation_core::{Counters, Frame, Phase, Records};
use mcrs_minecraft_snbt::parse_tag;
use mcrs_test_alloc::allocations;

use crate::harness::{Session, counted, encoded, id, var_int};

const CONTAINER: i32 = 1;
const COMPONENT: &str = "minecraft:data_component_type";
const PREDICATE: &str = "minecraft:data_component_predicate_type";
const BAD_LOCK: &str = "{items:5}";
const NO_OVERLAY: u8 = 0;

type Components = Vec<(&'static str, Vec<u8>)>;

fn stack(protocol: i32, item: &str, components: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut out = [
        var_int(1),
        var_int(id(protocol, "minecraft:item", item)),
        var_int(i32::try_from(components.len()).unwrap()),
        var_int(0),
    ]
    .concat();
    for (key, value) in components {
        out.extend(var_int(id(protocol, COMPONENT, key)));
        out.extend(value);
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

fn nbt(snbt: &str) -> Vec<u8> {
    encoded(&parse_tag(snbt).unwrap())
}

fn lock(snbt: &str) -> (&'static str, Vec<u8>) {
    ("minecraft:lock", nbt(snbt))
}

fn nested(protocol: i32, components: &[(&str, Vec<u8>)]) -> (&'static str, Vec<u8>) {
    let inner = stack(protocol, "minecraft:stone", components);
    ("minecraft:container", [var_int(1), inner].concat())
}

fn exact(protocol: i32, components: &[(&str, Vec<u8>)]) -> (&'static str, Vec<u8>) {
    let mut predicate = [
        var_int(1),
        vec![0, 0, 0],
        var_int(i32::try_from(components.len()).unwrap()),
    ]
    .concat();
    for (key, value) in components {
        predicate.extend(var_int(id(protocol, COMPONENT, key)));
        predicate.extend(value);
    }
    predicate.extend(var_int(0));
    ("minecraft:can_break", predicate)
}

fn partial(protocol: i32, snbt: &str) -> (&'static str, Vec<u8>) {
    let predicate = [
        var_int(1),
        vec![0, 0, 0],
        var_int(0),
        var_int(1),
        var_int(id(protocol, PREDICATE, "minecraft:container")),
        nbt(snbt),
    ]
    .concat();
    ("minecraft:can_break", predicate)
}

fn size(value: i32) -> (&'static str, Vec<u8>) {
    ("minecraft:max_stack_size", var_int(value))
}

#[test]
fn a_lock_with_no_1_21_8_form_leaves_its_direct_holder() {
    let cases: [(&str, fn(i32) -> Components, fn(i32) -> Components, u64); 10] = [
        ("top lock", |_| vec![lock(BAD_LOCK)], |_| vec![], 1),
        (
            "kept top lock",
            |_| vec![lock("{items:\"minecraft:copper_nugget\"}")],
            |_| vec![lock("{items:\"minecraft:iron_nugget\"}")],
            0,
        ),
        (
            "nested lock before another entry",
            |p| vec![nested(p, &[lock(BAD_LOCK), size(16)])],
            |p| vec![nested(p, &[size(16)])],
            1,
        ),
        (
            "kept nested lock",
            |p| vec![nested(p, &[lock("{items:\"minecraft:stone\"}"), size(16)])],
            |p| vec![nested(p, &[lock("{items:\"minecraft:stone\"}"), size(16)])],
            0,
        ),
        (
            "lock in an exact list",
            |p| vec![exact(p, &[lock(BAD_LOCK)])],
            |p| vec![exact(p, &[])],
            1,
        ),
        (
            "kept lock in an exact list",
            |p| vec![exact(p, &[lock("{items:\"minecraft:stone\"}")])],
            |p| vec![exact(p, &[lock("{items:\"minecraft:stone\"}")])],
            0,
        ),
        (
            "inner lock of a kept lock",
            |_| vec![lock("{components:{\"minecraft:lock\":{items:5}}}")],
            |_| vec![lock("{components:{}}")],
            1,
        ),
        (
            "kept inner lock",
            |_| {
                vec![lock(
                    "{components:{\"minecraft:lock\":{items:\"minecraft:stone\"}}}",
                )]
            },
            |_| {
                vec![lock(
                    "{components:{\"minecraft:lock\":{items:\"minecraft:stone\"}}}",
                )]
            },
            0,
        ),
        (
            "kept partial predicate",
            |p| {
                vec![partial(
                    p,
                    "{items:{contains:[{items:\"minecraft:copper_nugget\"}]}}",
                )]
            },
            |p| {
                vec![partial(
                    p,
                    "{items:{contains:[{items:\"minecraft:iron_nugget\"}]}}",
                )]
            },
            0,
        ),
        (
            "lock in a partial predicate",
            |p| {
                vec![partial(
                    p,
                    "{items:{contains:[{components:{\"minecraft:lock\":{items:5}}}]}}",
                )]
            },
            |p| vec![partial(p, "{items:{contains:[{components:{}}]}}")],
            1,
        ),
    ];
    for (name, newer, older, degraded) in cases {
        let mut session = Session::new();
        let got = session.down(
            Phase::Game,
            source::CONTAINER_SET_SLOT,
            &slot(stack(773, "minecraft:chest", &newer(773))),
        );
        assert_eq!(
            got,
            [(
                target::CONTAINER_SET_SLOT,
                slot(stack(772, "minecraft:chest", &older(772)))
            )],
            "{name}"
        );
        assert_eq!(session.counters(), counted(0, degraded), "{name}");
    }
}

fn chat(snbt: &str) -> Vec<u8> {
    [nbt(snbt), vec![NO_OVERLAY]].concat()
}

fn show_item(id: &str, count: &str, components: &str) -> String {
    format!(
        "{{text:\"a\",hover_event:{{action:\"show_item\",id:\"{id}\",count:{count},components:{{{components}}}}}}}"
    )
}

#[test]
fn a_hover_loses_each_value_with_no_1_21_8_form() {
    let stone = "minecraft:stone";
    let cases = [
        (
            "wrong form",
            show_item(stone, "1", "\"minecraft:max_stack_size\":{a:1b}"),
            show_item(stone, "1", ""),
            1,
        ),
        (
            "kept value",
            show_item(stone, "1", "\"minecraft:max_stack_size\":16"),
            show_item(stone, "1", "\"minecraft:max_stack_size\":16"),
            0,
        ),
        (
            "unknown key",
            show_item(stone, "1", "\"minecraft:no_such_type\":1"),
            show_item(stone, "1", ""),
            1,
        ),
        (
            "unknown removal",
            show_item(stone, "1", "\"!minecraft:no_such_type\":{}"),
            show_item(stone, "1", ""),
            0,
        ),
        (
            "lock and substitute",
            show_item(
                "minecraft:copper_nugget",
                "1",
                "\"minecraft:lock\":{items:5}",
            ),
            show_item("minecraft:iron_nugget", "1", ""),
            1,
        ),
        (
            "count",
            show_item(stone, "\"x\"", "\"minecraft:max_stack_size\":{a:1b}"),
            "{text:\"a\"}".to_string(),
            1,
        ),
    ];
    for (name, newer, older, degraded) in cases {
        let mut session = Session::new();
        let got = session.down(Phase::Game, source::SYSTEM_CHAT, &chat(&newer));
        assert_eq!(got, [(target::SYSTEM_CHAT, chat(&older))], "{name}");
        assert_eq!(session.counters(), counted(0, degraded), "{name}");
    }
}

#[test]
fn a_warm_stack_with_no_saved_nbt_translates_without_allocating() {
    let body = slot(stack(
        773,
        "minecraft:copper_nugget",
        &[size(16), ("minecraft:repair_cost", var_int(2))],
    ));
    let mut session = Session::new();
    let mut buf = Vec::new();
    let mut run = |buf: &mut Vec<u8>| {
        buf.clear();
        down(
            &session.hop,
            &mut session.state,
            Phase::Game,
            Frame {
                id: source::CONTAINER_SET_SLOT,
                body: &body,
            },
            &mut Records { buf },
        )
        .unwrap();
    };
    run(&mut buf);
    run(&mut buf);

    let before = allocations();
    run(&mut buf);
    assert_eq!(allocations() - before, 0);
}

#[test]
fn entity_data_with_no_1_21_10_type_leaves_the_stack_of_the_client() {
    let creative = |stack: Vec<u8>| [7i16.to_be_bytes().to_vec(), stack].concat();
    let mut session = Session::new();
    let got = session.up(
        Phase::Game,
        older::SET_CREATIVE_MODE_SLOT,
        &creative(stack(
            772,
            "minecraft:armor_stand",
            &[("minecraft:entity_data", nbt("{a:1b}")), size(16)],
        )),
    );
    assert_eq!(
        got,
        [(
            newer::SET_CREATIVE_MODE_SLOT,
            creative(stack(773, "minecraft:armor_stand", &[size(16)]))
        )]
    );
    assert_eq!(
        session.counters(),
        Counters {
            pruned: 1,
            ..Counters::default()
        }
    );
}

#[test]
fn a_lock_from_the_client_takes_the_1_21_10_keys_or_leaves_its_holder() {
    let creative = |stack: Vec<u8>| [7i16.to_be_bytes().to_vec(), stack].concat();
    let table: [(Components, Components, u64); 4] = [
        (
            vec![lock("{items:\"minecraft:chain\"}"), size(16)],
            vec![lock("{items:\"minecraft:iron_chain\"}"), size(16)],
            0,
        ),
        (
            vec![lock("{items:\"chain\",count:2}")],
            vec![lock("{items:\"minecraft:iron_chain\",count:2}")],
            0,
        ),
        (vec![lock(BAD_LOCK), size(16)], vec![size(16)], 1),
        (
            vec![nested(772, &[lock(BAD_LOCK), size(8)])],
            vec![nested(773, &[size(8)])],
            1,
        ),
    ];
    for (sent, expected, pruned) in table {
        let mut session = Session::new();
        let got = session.up(
            Phase::Game,
            older::SET_CREATIVE_MODE_SLOT,
            &creative(stack(772, "minecraft:chest", &sent)),
        );
        assert_eq!(
            got,
            [(
                newer::SET_CREATIVE_MODE_SLOT,
                creative(stack(773, "minecraft:chest", &expected))
            )]
        );
        assert_eq!(
            session.counters(),
            Counters {
                pruned,
                ..Counters::default()
            }
        );
    }
}

fn debug_stick(snbt: &str) -> (&'static str, Vec<u8>) {
    ("minecraft:debug_stick_state", nbt(snbt))
}

#[test]
fn a_debug_stick_keeps_the_state_of_the_1_21_8_blocks() {
    let table: [(&str, Components, Components, u64); 5] = [
        (
            "the renamed chain takes its 1.21.8 key",
            vec![debug_stick(
                "{\"minecraft:iron_chain\":\"axis\",\"minecraft:oak_log\":\"axis\"}",
            )],
            vec![debug_stick(
                "{\"minecraft:chain\":\"axis\",\"minecraft:oak_log\":\"axis\"}",
            )],
            0,
        ),
        (
            "a block that only 1.21.10 has leaves the state",
            vec![debug_stick(
                "{\"minecraft:copper_chest\":\"facing\",\"minecraft:oak_log\":\"axis\"}",
            )],
            vec![debug_stick("{\"minecraft:oak_log\":\"axis\"}")],
            1,
        ),
        (
            "a state of only new blocks stays empty",
            vec![debug_stick("{\"minecraft:copper_chest\":\"facing\"}")],
            vec![debug_stick("{}")],
            1,
        ),
        (
            "a nested stack changes its state",
            vec![nested(
                773,
                &[debug_stick("{\"minecraft:copper_chest\":\"facing\"}")],
            )],
            vec![nested(772, &[debug_stick("{}")])],
            1,
        ),
        (
            "the state in the components of a lock changes",
            vec![lock(
                "{components:{\"minecraft:debug_stick_state\":{\"minecraft:copper_chest\":\"facing\",\"minecraft:iron_chain\":\"axis\"}}}",
            )],
            vec![lock(
                "{components:{\"minecraft:debug_stick_state\":{\"minecraft:chain\":\"axis\"}}}",
            )],
            1,
        ),
    ];
    for (name, newer, older, degraded) in table {
        let mut session = Session::new();
        let got = session.down(
            Phase::Game,
            source::CONTAINER_SET_SLOT,
            &slot(stack(773, "minecraft:debug_stick", &newer)),
        );
        assert_eq!(
            got,
            [(
                target::CONTAINER_SET_SLOT,
                slot(stack(772, "minecraft:debug_stick", &older))
            )],
            "{name}"
        );
        assert_eq!(session.counters(), counted(0, degraded), "{name}");
    }
    let creative = |protocol, state: &str| {
        [
            7i16.to_be_bytes().to_vec(),
            stack(protocol, "minecraft:debug_stick", &[debug_stick(state)]),
        ]
        .concat()
    };
    let mut session = Session::new();
    let got = session.up(
        Phase::Game,
        older::SET_CREATIVE_MODE_SLOT,
        &creative(772, "{\"minecraft:chain\":\"axis\"}"),
    );
    assert_eq!(
        got,
        [(
            newer::SET_CREATIVE_MODE_SLOT,
            creative(773, "{\"minecraft:iron_chain\":\"axis\"}")
        )]
    );
    assert_eq!(session.counters(), Counters::default());
}

fn show_entity(uuid: &str) -> String {
    format!(
        "{{text:\"a\",hover_event:{{action:\"show_entity\",id:\"minecraft:pig\",uuid:{uuid}}}}}"
    )
}

#[test]
fn a_hover_of_an_entity_keeps_only_a_uuid_of_the_1_21_8_form() {
    let removed = "{text:\"a\"}".to_string();
    let table = [
        ("[I;1,2,3,4]", None),
        ("[1,2,3,4]", None),
        ("\"0000000A-000b-00Cd-0000-0000000000eF\"", None),
        ("[I;1,2,3]", Some(removed.clone())),
        (
            "\"0000000A-000b-00Cd-0000-0000000000e\"",
            Some(removed.clone()),
        ),
        (
            "\"0000000A000b-00Cd-0000-0000000000eFF\"",
            Some(removed.clone()),
        ),
        ("[1L,2L,3L,4L]", Some(removed)),
    ];
    for (uuid, older) in table {
        let newer = show_entity(uuid);
        let degraded = u64::from(older.is_some());
        let older = older.unwrap_or_else(|| newer.clone());
        let mut session = Session::new();
        let got = session.down(Phase::Game, source::SYSTEM_CHAT, &chat(&newer));
        assert_eq!(got, [(target::SYSTEM_CHAT, chat(&older))], "{uuid}");
        assert_eq!(session.counters(), counted(0, degraded), "{uuid}");
    }
}

#[test]
fn a_creative_stack_keeps_the_length_of_each_value_entry_going_up() {
    let lengthed = |protocol, components: &[(&str, Vec<u8>)]| {
        let mut out = [
            var_int(1),
            var_int(id(protocol, "minecraft:item", "minecraft:chest")),
            var_int(i32::try_from(components.len()).unwrap()),
            var_int(0),
        ]
        .concat();
        for (key, value) in components {
            out.extend(var_int(id(protocol, COMPONENT, key)));
            out.extend(var_int(i32::try_from(value.len()).unwrap()));
            out.extend(value);
        }
        [37i16.to_be_bytes().to_vec(), out].concat()
    };
    let captured = [
        0x00, 0x25, 0x01, 0xbf, 0x02, 0x01, 0x00, 0x45, 0x21, 0x0a, 0x08, 0x00, 0x05, 0x69, 0x74,
        0x65, 0x6d, 0x73, 0x00, 0x15, 0x6d, 0x69, 0x6e, 0x65, 0x63, 0x72, 0x61, 0x66, 0x74, 0x3a,
        0x69, 0x72, 0x6f, 0x6e, 0x5f, 0x6e, 0x75, 0x67, 0x67, 0x65, 0x74, 0x00,
    ];
    let table: [(Vec<u8>, Vec<u8>, u64); 3] = [
        (
            captured.to_vec(),
            lengthed(773, &[lock("{items:\"minecraft:iron_nugget\"}")]),
            0,
        ),
        (
            lengthed(772, &[lock("{items:\"minecraft:chain\"}"), size(16)]),
            lengthed(773, &[lock("{items:\"minecraft:iron_chain\"}"), size(16)]),
            0,
        ),
        (
            lengthed(772, &[lock(BAD_LOCK), size(16)]),
            lengthed(773, &[size(16)]),
            1,
        ),
    ];
    for (sent, expected, pruned) in table {
        let mut session = Session::new();
        let got = session.up_raw(Phase::Game, older::SET_CREATIVE_MODE_SLOT, &sent);
        assert_eq!(got, [(newer::SET_CREATIVE_MODE_SLOT, expected)]);
        assert_eq!(
            session.counters(),
            Counters {
                pruned,
                ..Counters::default()
            }
        );
    }
}
