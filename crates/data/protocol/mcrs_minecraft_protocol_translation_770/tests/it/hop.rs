use std::collections::BTreeMap;
use std::sync::LazyLock;

use mcrs_minecraft_protocol::frame::Translated;
use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol::{Decode, Encode, VarInt, record_packets};
use mcrs_minecraft_protocol_clientbound::packet_ids::v771::play_clientbound as source;
use mcrs_minecraft_protocol_serverbound::packet_ids::v770::play_serverbound as older;
use mcrs_minecraft_protocol_translation_770::{HOP, State};
use mcrs_minecraft_protocol_translation_core::{
    Edits, Frame, HopContext, Phase, Records, Schema, SessionState, Settings,
};
use mcrs_minecraft_protocol_translation_rules::{self as rules, Ctx};

const NEWER: i32 = 771;
const OLDER: i32 = 770;

type Registries = BTreeMap<String, Vec<String>>;

fn registries(protocol: i32) -> Registries {
    let path = format!(
        "{}/assets/mcrs/protocol_translation/{protocol}/registries.json",
        std::fs::canonicalize("../../../..").unwrap().display()
    );
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

pub(crate) fn id(protocol: i32, registry: &str, key: &str) -> i32 {
    static NEWER_KEYS: LazyLock<Registries> = LazyLock::new(|| registries(NEWER));
    static OLDER_KEYS: LazyLock<Registries> = LazyLock::new(|| registries(OLDER));
    let keys = if protocol == NEWER {
        &NEWER_KEYS
    } else {
        &OLDER_KEYS
    };
    let key = format!("minecraft:{key}");
    let at = keys[&format!("minecraft:{registry}")]
        .iter()
        .position(|other| *other == key);
    i32::try_from(at.unwrap()).unwrap()
}

pub(crate) fn encoded(value: impl Encode) -> Vec<u8> {
    let mut out = Vec::new();
    value.encode(&mut out).unwrap();
    out
}

pub(crate) fn var(value: i32) -> Vec<u8> {
    encoded(VarInt(value))
}

fn item(protocol: i32, key: &str) -> Vec<u8> {
    var(id(protocol, "item", key))
}

fn component(protocol: i32, key: &str) -> Vec<u8> {
    var(id(protocol, "data_component_type", key))
}

pub(crate) fn holder(protocol: i32, sound: &str) -> Vec<u8> {
    var(id(protocol, "sound_event", sound) + 1)
}

struct Run {
    hop: HopContext,
    session: SessionState,
}

impl Run {
    fn new() -> Self {
        let (newer, older) = (Schema::of(NEWER).unwrap(), Schema::of(OLDER).unwrap());
        Self {
            hop: HopContext::new(newer, older).unwrap(),
            session: SessionState::new(Settings::default()),
        }
    }

    fn send(&mut self, up: bool, packet: i32, body: &[u8]) -> Vec<u8> {
        let mut buf = Vec::new();
        let (mut edits, mut rebuilt) = (Edits::default(), Vec::new());
        let mut transform = State::default();
        let mut ctx = Ctx::new(
            &self.hop,
            &mut self.session,
            &mut transform,
            Records {
                buf: &mut buf,
                edits: &mut edits,
            },
            &mut rebuilt,
        );
        let frame = Frame { id: packet, body };
        let translated = if up {
            rules::up(&HOP, &mut ctx, Phase::Game, frame)
        } else {
            rules::down(&HOP, &mut ctx, Phase::Game, frame)
        }
        .unwrap();
        if translated == Translated::Unchanged {
            return body.to_vec();
        }
        let mut records = record_packets(&buf);
        let mut record = records.next().unwrap().unwrap();
        assert_eq!(records.next(), None, "one record");
        VarInt::decode(&mut record).unwrap();
        record.to_vec()
    }
}

fn modifier(protocol: i32, attribute: &str, display: Option<i32>) -> Vec<u8> {
    [
        var(id(protocol, "attribute", attribute)),
        encoded("minecraft:m"),
        encoded(2.0f64),
        var(0),
        var(6),
        display.map(var).unwrap_or_default(),
    ]
    .concat()
}

fn equippable(protocol: i32, sound: &str, allowed: &[&str]) -> Vec<u8> {
    let allowed_ids: Vec<u8> = allowed
        .iter()
        .flat_map(|entity| var(id(protocol, "entity_type", entity)))
        .collect();
    [
        var(6),
        holder(protocol, sound),
        encoded(Some("minecraft:white_harness")),
        encoded(None::<&str>),
        encoded(true),
        var(i32::try_from(allowed.len()).unwrap() + 1),
        allowed_ids,
        vec![1, 1, 1, 0],
    ]
    .concat()
}

#[test]
fn modifiers_and_equippable_lose_the_new_fields_on_the_way_down() {
    let mut run = Run::new();
    let head = |protocol| [var(1), item(protocol, "stick"), var(2), var(0)].concat();
    let body = [
        head(NEWER),
        component(NEWER, "attribute_modifiers"),
        var(2),
        modifier(NEWER, "camera_distance", Some(0)),
        modifier(NEWER, "armor", Some(1)),
        component(NEWER, "equippable"),
        equippable(NEWER, "entity.happy_ghast.equip", &["happy_ghast", "cow"]),
        vec![1],
        holder(NEWER, "item.shears.snip"),
    ]
    .concat();
    let expected = [
        head(OLDER),
        component(OLDER, "attribute_modifiers"),
        var(1),
        modifier(OLDER, "armor", None),
        component(OLDER, "equippable"),
        equippable(OLDER, "entity.horse.saddle", &["ghast", "cow"]),
    ]
    .concat();

    assert_eq!(run.send(false, source::SET_CURSOR_ITEM, &body), expected);
    assert_eq!(run.session.counters.degraded, 2);
}

fn creative(protocol: i32, values: [(&str, Vec<u8>); 2]) -> Vec<u8> {
    let mut body = [vec![0, 36], var(1), item(protocol, "stick"), var(2), var(0)].concat();
    for (key, value) in values {
        body.extend(component(protocol, key));
        body.extend(var(i32::try_from(value.len()).unwrap()));
        body.extend(value);
    }
    body
}

#[test]
fn modifiers_and_equippable_get_the_new_fields_on_the_way_up() {
    let mut run = Run::new();
    let body = creative(
        OLDER,
        [
            (
                "attribute_modifiers",
                [var(1), modifier(OLDER, "armor", None)].concat(),
            ),
            (
                "equippable",
                equippable(OLDER, "entity.horse.saddle", &["cow"]),
            ),
        ],
    );
    let expected = creative(
        NEWER,
        [
            (
                "attribute_modifiers",
                [var(1), modifier(NEWER, "armor", Some(0))].concat(),
            ),
            (
                "equippable",
                [
                    equippable(NEWER, "entity.horse.saddle", &["cow"]),
                    vec![0],
                    holder(NEWER, "item.shears.snip"),
                ]
                .concat(),
            ),
        ],
    );

    assert_eq!(
        run.send(true, older::SET_CREATIVE_MODE_SLOT, &body),
        expected
    );
}

#[test]
fn a_new_item_takes_its_substitute_with_what_the_substitute_lacks() {
    let rows: [(&str, &str, Vec<u8>); 3] = [
        (
            "dried_ghast",
            "sniffer_egg",
            [var(1), var(0), component(OLDER, "rarity"), var(0)].concat(),
        ),
        (
            "happy_ghast_spawn_egg",
            "ghast_spawn_egg",
            [var(0), var(0)].concat(),
        ),
        (
            "music_disc_tears",
            "music_disc_13",
            [
                var(1),
                var(0),
                component(OLDER, "jukebox_playable"),
                vec![0],
                encoded("minecraft:tears"),
            ]
            .concat(),
        ),
    ];
    for (key, substitute, components) in rows {
        let body = [var(1), item(NEWER, key), var(0), var(0)].concat();
        let expected = [var(1), item(OLDER, substitute), components].concat();

        assert_eq!(
            Run::new().send(false, source::SET_CURSOR_ITEM, &body),
            expected,
            "{key}"
        );
    }
}

#[test]
fn a_harness_takes_horse_armor_that_equips_as_a_harness() {
    let body = [var(1), item(NEWER, "white_harness"), var(0), var(0)].concat();
    let sent = Run::new().send(false, source::SET_CURSOR_ITEM, &body);
    let head = [
        var(1),
        item(OLDER, "leather_horse_armor"),
        var(3),
        var(0),
        component(OLDER, "attribute_modifiers"),
        var(0),
        component(OLDER, "equippable"),
        var(6),
        holder(OLDER, "entity.horse.saddle"),
    ]
    .concat();
    let tail = [component(OLDER, "dyed_color"), encoded(0x00f9_fffe_i32)].concat();

    assert!(sent.starts_with(&head), "{sent:?}");
    assert!(sent.ends_with(&tail), "{sent:?}");
}

fn chat(action: &str) -> NbtTag {
    let mut click = NbtCompound::new();
    click.put_string("action", action.to_string());
    let mut text = NbtCompound::new();
    text.put_string("text", "minecraft:dried_ghast".to_string());
    text.put("click_event", NbtTag::Compound(click));
    NbtTag::Compound(text)
}

#[test]
fn a_click_that_the_older_client_lacks_is_removed() {
    for (action, removed) in [("show_dialog", true), ("custom", true), ("open_url", false)] {
        let mut run = Run::new();
        let body = [encoded(chat(action)), vec![0]].concat();
        let mut expected = chat(action);
        if removed && let NbtTag::Compound(text) = &mut expected {
            text.child_tags.retain(|(name, _)| name != "click_event");
        }
        let sent = run.send(false, source::SYSTEM_CHAT, &body);

        assert_eq!(sent, [encoded(expected), vec![0]].concat(), "{action}");
        assert_eq!(
            run.session.counters.degraded,
            u64::from(removed),
            "{action}"
        );
    }
}

#[test]
fn a_click_on_a_page_of_a_book_in_a_hover_is_removed() {
    let compound = |fields: Vec<(&str, NbtTag)>| {
        let mut compound = NbtCompound::new();
        for (name, value) in fields {
            compound.put(name, value);
        }
        NbtTag::Compound(compound)
    };
    let book = |[bare, raw, filtered]: [NbtTag; 3]| {
        let pages = vec![bare, compound(vec![("raw", raw), ("filtered", filtered)])];
        let content = compound(vec![
            ("title", NbtTag::String("t".into())),
            ("author", NbtTag::String("a".into())),
            ("pages", NbtTag::List(pages)),
        ]);
        let components = compound(vec![("minecraft:written_book_content", content)]);
        let hover = compound(vec![
            ("action", NbtTag::String("show_item".into())),
            ("id", NbtTag::String("minecraft:written_book".into())),
            ("components", components),
        ]);
        let text = compound(vec![
            ("text", NbtTag::String("book".into())),
            ("hover_event", hover),
        ]);
        [encoded(text), vec![0]].concat()
    };
    let silent = compound(vec![(
        "text",
        NbtTag::String("minecraft:dried_ghast".into()),
    )]);
    let mut run = Run::new();
    let sent = run.send(
        false,
        source::SYSTEM_CHAT,
        &book(["show_dialog", "custom", "show_dialog"].map(chat)),
    );

    assert_eq!(sent, book([silent.clone(), silent.clone(), silent]));
    assert_eq!(run.session.counters.degraded, 3);
}

#[test]
fn a_claim_names_the_ids_of_the_newer_release() {
    let claim = |protocol| {
        [
            var(0),
            var(1),
            vec![0, 36, 0],
            var(0),
            var(0),
            vec![1],
            item(protocol, "stick"),
            var(1),
            var(1),
            component(protocol, "dyed_color"),
            encoded(7i32),
            var(0),
        ]
        .concat()
    };

    assert_eq!(
        Run::new().send(true, older::CONTAINER_CLICK, &claim(OLDER)),
        claim(NEWER)
    );
}

fn dried_ghast(protocol: i32, count: i32) -> Vec<u8> {
    let stack = |key, components| [var(count), item(protocol, key), components].concat();
    if protocol == NEWER {
        stack("dried_ghast", [var(0), var(0)].concat())
    } else {
        let rarity = [var(1), var(0), component(OLDER, "rarity"), var(0)].concat();
        stack("sniffer_egg", rarity)
    }
}

#[test]
fn a_stack_in_a_component_takes_its_substitute() {
    let holders = |protocol| {
        let stack = dried_ghast(protocol, 3);
        [
            ("use_remainder", stack.clone()),
            (
                "bundle_contents",
                [var(2), stack.clone(), stack.clone()].concat(),
            ),
            ("charged_projectiles", [var(1), stack.clone()].concat()),
            ("container", [var(3), var(0), stack, var(0)].concat()),
        ]
    };
    let body = |protocol, key: &str, value: &[u8]| {
        let head = [var(1), item(protocol, "stick"), var(1), var(0)].concat();
        [head, component(protocol, key), value.to_vec()].concat()
    };
    for ((key, newer), (_, older)) in holders(NEWER).into_iter().zip(holders(OLDER)) {
        assert_eq!(
            Run::new().send(false, source::SET_CURSOR_ITEM, &body(NEWER, key, &newer)),
            body(OLDER, key, &older),
            "{key}"
        );
    }
}

#[test]
fn a_displayed_stack_has_its_count_before_its_item() {
    let advancement = |protocol| {
        [
            vec![0],
            var(1),
            encoded("mcrs:a"),
            vec![0, 1],
            encoded(chat("open_url")),
            encoded(chat("open_url")),
            dried_ghast(protocol, 2),
            var(0),
            encoded(0i32),
            encoded(0.0f32),
            encoded(0.0f32),
            var(0),
            vec![0],
            var(0),
            var(0),
            vec![0],
        ]
        .concat()
    };
    let recipe = |protocol| {
        [
            var(0),
            var(1),
            var(2),
            item(protocol, "stick"),
            var(id(protocol, "slot_display", "item_stack")),
            dried_ghast(protocol, 2),
        ]
        .concat()
    };
    for (packet, newer, older) in [
        (
            source::UPDATE_ADVANCEMENTS,
            advancement(NEWER),
            advancement(OLDER),
        ),
        (source::UPDATE_RECIPES, recipe(NEWER), recipe(OLDER)),
    ] {
        assert_eq!(Run::new().send(false, packet, &newer), older, "{packet}");
    }
}

#[test]
fn a_component_in_entity_data_ends_where_its_value_ends() {
    for (key, value) in [
        (
            "provides_banner_patterns",
            encoded("minecraft:pattern_item/flower"),
        ),
        (
            "chicken/variant",
            [vec![0], encoded("minecraft:cold")].concat(),
        ),
        ("chicken/variant", vec![1, 1]),
    ] {
        let body = |protocol| {
            [
                vec![5, 8, 7],
                var(1),
                item(protocol, "stick"),
                var(1),
                var(0),
                component(protocol, key),
                value.clone(),
                vec![0xff],
            ]
            .concat()
        };

        assert_eq!(
            Run::new().send(false, source::SET_ENTITY_DATA, &body(NEWER)),
            body(OLDER),
            "{key}"
        );
    }
}

#[test]
fn a_predicate_that_names_a_new_attribute_is_removed_from_its_map() {
    let predicate = |attribute: &str| {
        let mut modifier = NbtCompound::new();
        modifier.put_string("attribute", format!("minecraft:{attribute}"));
        let mut contains = NbtCompound::new();
        contains.put_list("contains", vec![NbtTag::Compound(modifier)]);
        let mut value = NbtCompound::new();
        value.put("modifiers", NbtTag::Compound(contains));
        let registry = "data_component_predicate_type";
        [
            var(id(NEWER, registry, "attribute_modifiers")),
            encoded(NbtTag::Compound(value)),
        ]
        .concat()
    };
    let body = |protocol, predicates: &[&str]| {
        let predicates: Vec<Vec<u8>> = predicates.iter().map(|key| predicate(key)).collect();
        [
            [var(1), item(protocol, "stick"), var(1), var(0)].concat(),
            component(protocol, "can_break"),
            var(1),
            vec![0, 0, 0],
            var(0),
            var(i32::try_from(predicates.len()).unwrap()),
            predicates.concat(),
        ]
        .concat()
    };
    for (sent, kept) in [
        (&["camera_distance"][..], &[][..]),
        (&["camera_distance", "armor"], &["armor"]),
        (&["armor", "waypoint_transmit_range"], &["armor"]),
    ] {
        let mut run = Run::new();
        assert_eq!(
            run.send(false, source::SET_CURSOR_ITEM, &body(NEWER, sent)),
            body(OLDER, kept),
            "{sent:?}"
        );
        assert_eq!(run.session.counters.degraded, 1, "{sent:?}");
    }
}
