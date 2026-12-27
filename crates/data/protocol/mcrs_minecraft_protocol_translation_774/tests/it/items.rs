use std::borrow::Cow;

use mcrs_minecraft_protocol::configuration::{ClientboundRegistryData, Entry};
use mcrs_minecraft_protocol_clientbound::packet_ids::v774::play_clientbound as target;
use mcrs_minecraft_protocol_clientbound::packet_ids::v775::configuration_clientbound;
use mcrs_minecraft_protocol_clientbound::packet_ids::v775::play_clientbound as source;
use mcrs_minecraft_protocol_serverbound::packet_ids::v774::play_serverbound as older;
use mcrs_minecraft_protocol_serverbound::packet_ids::v775::play_serverbound as newer;
use mcrs_minecraft_protocol_translation_core::Phase;
use mcrs_minecraft_resource::rl;
use mcrs_minecraft_snbt::parse_tag;

use crate::harness::{Session, counted, encoded, id, keys, var_int};

const CONTAINER: i32 = 1;
const STONECUTTER: i32 = 3;
const WITH_ANY_POTION: i32 = 2;
const ONLY_WITH_COMPONENT: i32 = 3;
const ITEM: i32 = 4;
const DYED: i32 = 7;
const OLDER_ITEM: i32 = 2;
const OLDER_ITEM_STACK: i32 = 3;
const OLDER_COMPOSITE: i32 = 7;
const PRESENT: u8 = 1;
const NO_COLOUR_EFFECTS_OR_NAME: [u8; 3] = [0; 3];
const MAP: i32 = 5;
const COLOUR: [u8; 4] = [0, 0x12, 0x34, 0x56];

fn item(protocol: i32, key: &str) -> i32 {
    id(protocol, "minecraft:item", key)
}

fn component(protocol: i32, key: &str) -> i32 {
    id(protocol, "minecraft:data_component_type", key)
}

fn item_display(protocol: i32, kind: i32, key: &str) -> Vec<u8> {
    [var_int(kind), var_int(item(protocol, key))].concat()
}

fn potion_stack(potion: i32) -> Vec<u8> {
    [
        var_int(OLDER_ITEM_STACK),
        var_int(1),
        var_int(item(774, "minecraft:potion")),
        var_int(1),
        var_int(0),
        var_int(component(774, "minecraft:potion_contents")),
        vec![PRESENT],
        var_int(potion),
        NO_COLOUR_EFFECTS_OR_NAME.to_vec(),
    ]
    .concat()
}

#[test]
fn a_potion_display_becomes_a_composite_of_potion_stacks() {
    let input = [
        var_int(CONTAINER),
        var_int(STONECUTTER),
        var_int(WITH_ANY_POTION),
        item_display(775, ITEM, "minecraft:potion"),
        var_int(ONLY_WITH_COMPONENT),
        item_display(775, ITEM, "minecraft:stone"),
        var_int(component(775, "minecraft:dye")),
        var_int(DYED),
        item_display(775, ITEM, "minecraft:red_dye"),
        item_display(775, ITEM, "minecraft:leather_helmet"),
    ]
    .concat();
    let potions = i32::try_from(keys(774, "minecraft:potion").len()).unwrap();
    let expected = [
        var_int(CONTAINER),
        var_int(STONECUTTER),
        var_int(OLDER_COMPOSITE),
        var_int(potions),
        (0..potions).flat_map(potion_stack).collect(),
        item_display(774, OLDER_ITEM, "minecraft:stone"),
        item_display(774, OLDER_ITEM, "minecraft:leather_helmet"),
    ]
    .concat();
    let mut session = Session::new();
    let got = session.down(Phase::Game, source::PLACE_GHOST_RECIPE, &input);
    assert_eq!(got, [(target::PLACE_GHOST_RECIPE, expected)]);
    assert_eq!(session.counters(), counted(0, 3));
}

fn stack(protocol: i32, added: &[(&str, &[u8])]) -> Vec<u8> {
    let mut out = [
        var_int(1),
        var_int(item(protocol, "minecraft:filled_map")),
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

#[test]
fn a_stack_takes_the_1_21_11_component_ids() {
    let map = var_int(MAP);
    let added: [(&str, &[u8]); 2] = [
        ("minecraft:map_id", &map),
        ("minecraft:dyed_color", &COLOUR),
    ];
    let slot = |protocol| {
        [
            var_int(CONTAINER),
            var_int(0),
            7i16.to_be_bytes().to_vec(),
            stack(protocol, &added),
        ]
        .concat()
    };
    let mut session = Session::new();
    let got = session.down(Phase::Game, source::CONTAINER_SET_SLOT, &slot(775));
    assert_eq!(got, [(target::CONTAINER_SET_SLOT, slot(774))]);
    let creative = |protocol| [7i16.to_be_bytes().to_vec(), stack(protocol, &added)].concat();
    let got = session.up(Phase::Game, older::SET_CREATIVE_MODE_SLOT, &creative(774));
    assert_eq!(got, [(newer::SET_CREATIVE_MODE_SLOT, creative(775))]);
    assert_eq!(session.counters(), counted(0, 0));
}

const CHICKEN: &str = "minecraft:chicken/variant";
const NAUTILUS: &str = "minecraft:zombie_nautilus/variant";
const BANNER_PATTERNS: &str = "minecraft:provides_banner_patterns";
const DAMAGE_RESISTANT: &str = "minecraft:damage_resistant";

const DAMAGE_TYPE: &str = "minecraft:damage_type";
const ENTRY_OR_KEY: [(&str, &[u8]); 6] = [
    ("minecraft:jukebox_playable", &[1]),
    ("minecraft:instrument", &[1]),
    ("minecraft:provides_trim_material", &[1]),
    (DAMAGE_TYPE, &[1]),
    (CHICKEN, &[1]),
    (NAUTILUS, &[0]),
];

fn exact(protocol: i32) -> Vec<u8> {
    let mut out = var_int(i32::try_from(ENTRY_OR_KEY.len()).unwrap());
    for (key, value) in ENTRY_OR_KEY {
        out.extend(var_int(component(protocol, key)));
        if protocol == 774 {
            out.push(PRESENT);
        }
        out.extend_from_slice(value);
    }
    out
}

fn apple(protocol: i32) -> Vec<u8> {
    let entries = exact(protocol);
    let (count, entries) = entries.split_at(1);
    let (head, apple) = ([1], var_int(item(protocol, "minecraft:apple")));
    let (first, second) = if protocol == 774 {
        (head.to_vec(), apple)
    } else {
        (apple, head.to_vec())
    };
    [&first[..], &second, count, &[0], entries].concat()
}

fn nested(protocol: i32) -> [(&'static str, Vec<u8>); 5] {
    let listed = [vec![1], apple(protocol)].concat();
    let slots = if protocol == 774 {
        listed.clone()
    } else {
        [vec![1, PRESENT], apple(protocol)].concat()
    };
    [
        ("minecraft:bundle_contents", listed.clone()),
        ("minecraft:charged_projectiles", listed),
        ("minecraft:container", slots),
        ("minecraft:use_remainder", apple(protocol)),
        (
            "minecraft:can_break",
            [vec![1, 0, 0, 0], exact(protocol), vec![0]].concat(),
        ),
    ]
}

fn offers(protocol: i32, cost: &[u8]) -> Vec<u8> {
    let apple = var_int(item(protocol, "minecraft:apple"));
    let mut out = vec![1, 1];
    out.extend(&apple);
    out.push(1);
    out.extend_from_slice(cost);
    out.push(1);
    out.extend(&apple);
    out.extend([0, 0]);
    out.extend([0; 26]);
    out.extend([1, 0, 0, 0]);
    out
}

#[test]
fn a_component_takes_the_form_of_each_version() {
    let warm = |present: &[u8]| [present, &encoded(&"minecraft:warm")].concat();
    let tag = |head: &[u8]| [head, &encoded(&"minecraft:x")].concat();
    let flat = ENTRY_OR_KEY.map(|(key, value)| {
        let older = [&[PRESENT], value].concat();
        (key, value.to_vec(), older)
    });
    let deep = nested(775)
        .into_iter()
        .zip(nested(774))
        .map(|((key, newer_form), (_, older_form))| (key, newer_form, older_form));
    let tagged: [(&str, Vec<u8>, Vec<u8>); 2] = [
        (BANNER_PATTERNS, tag(&[0]), tag(&[])),
        (DAMAGE_RESISTANT, tag(&[0]), tag(&[])),
    ];
    let both: Vec<_> = flat.into_iter().chain(deep).chain(tagged).collect();
    let keyed: [(&str, Vec<u8>, Vec<u8>); 3] = [
        (CHICKEN, vec![1], warm(&[0])),
        (NAUTILUS, vec![1], warm(&[0])),
        (
            DAMAGE_TYPE,
            vec![1],
            [&[0][..], &encoded(&"minecraft:lava")].concat(),
        ),
    ];
    let slot = |protocol, added: &[(&str, &[u8])]| {
        [
            var_int(CONTAINER),
            var_int(0),
            7i16.to_be_bytes().to_vec(),
            stack(protocol, added),
        ]
        .concat()
    };
    let creative = |protocol, key, value: &[u8]| {
        [
            7i16.to_be_bytes().to_vec(),
            stack(protocol, &[(key, value)]),
        ]
        .concat()
    };
    let mut session = Session::new();
    let variants = [rl!("minecraft:temperate"), rl!("minecraft:warm")];
    for (registry, ids) in [
        (rl!("minecraft:chicken_variant"), variants.clone()),
        (rl!("minecraft:zombie_nautilus_variant"), variants),
        (
            rl!("minecraft:damage_type"),
            [rl!("minecraft:fall"), rl!("minecraft:lava")],
        ),
    ] {
        let entries = ids
            .map(|id| Entry {
                id,
                data: Some(Cow::Owned(parse_tag("{}").unwrap())),
            })
            .to_vec();
        session.down(
            Phase::Configuration,
            configuration_clientbound::REGISTRY_DATA,
            &encoded(&ClientboundRegistryData { registry, entries }),
        );
    }
    for (key, newer_form, older_form) in &both {
        let got = session.down(
            Phase::Game,
            source::CONTAINER_SET_SLOT,
            &slot(775, &[(key, newer_form)]),
        );
        let expected = slot(774, &[(key, older_form)]);
        assert_eq!(got, [(target::CONTAINER_SET_SLOT, expected)], "{key}");
    }
    for (key, newer_form, older_form) in both.iter().chain(&keyed) {
        let got = session.up(
            Phase::Game,
            older::SET_CREATIVE_MODE_SLOT,
            &creative(774, key, older_form),
        );
        let expected = creative(775, key, newer_form);
        assert_eq!(got, [(newer::SET_CREATIVE_MODE_SLOT, expected)], "{key}");
    }
    assert_eq!(session.counters(), counted(0, 0));
    let got = session.down(
        Phase::Game,
        source::MERCHANT_OFFERS,
        &offers(775, &exact(775)),
    );
    let expected = offers(774, &exact(774));
    assert_eq!(got, [(target::MERCHANT_OFFERS, expected)]);
    let listed = |protocol, count: u8, resistant: &[u8], damage: &[u8]| {
        let mut out = [vec![count], resistant.to_vec()].concat();
        out.extend(var_int(component(protocol, DAMAGE_TYPE)));
        out.extend_from_slice(damage);
        out
    };
    let resistant =
        |protocol| [var_int(component(protocol, DAMAGE_RESISTANT)), vec![2, 1]].concat();
    let mut removing = Session::new();
    let got = removing.down(
        Phase::Game,
        source::MERCHANT_OFFERS,
        &offers(775, &listed(775, 2, &resistant(775), &[1])),
    );
    let expected = offers(774, &listed(774, 1, &[], &[PRESENT, 1]));
    assert_eq!(got, [(target::MERCHANT_OFFERS, expected)]);
    assert_eq!(removing.counters(), counted(0, 1));
    for key in [BANNER_PATTERNS, DAMAGE_RESISTANT] {
        let mut session = Session::new();
        let got = session.down(
            Phase::Game,
            source::CONTAINER_SET_SLOT,
            &slot(775, &[(key, &[2, 1])]),
        );
        assert_eq!(got, [(target::CONTAINER_SET_SLOT, slot(774, &[]))], "{key}");
        assert_eq!(session.counters(), counted(0, 1), "{key}");
    }
}

fn removal(protocol: i32, key: &str, removed: &[&str]) -> Vec<u8> {
    let mut out = [
        var_int(CONTAINER),
        var_int(0),
        7i16.to_be_bytes().to_vec(),
        var_int(1),
        var_int(item(protocol, key)),
        var_int(0),
        var_int(i32::try_from(removed.len()).unwrap()),
    ]
    .concat();
    for component in removed {
        out.extend(var_int(self::component(protocol, component)));
    }
    out
}

#[test]
fn a_removed_source_only_type_counts_only_for_an_item_with_that_default() {
    let cases: [(&str, &str, u64); 2] = [
        ("a dye loses its default dye", "minecraft:red_dye", 1),
        ("another item has no default dye", "minecraft:stone", 0),
    ];
    for (name, key, degraded) in cases {
        let mut session = Session::new();
        let got = session.down(
            Phase::Game,
            source::CONTAINER_SET_SLOT,
            &removal(775, key, &["minecraft:dye", "minecraft:map_id"]),
        );
        assert_eq!(
            got,
            [(
                target::CONTAINER_SET_SLOT,
                removal(774, key, &["minecraft:map_id"])
            )],
            "{name}"
        );
        assert_eq!(session.counters(), counted(0, degraded), "{name}");
    }
}
