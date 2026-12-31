use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_shape::SHAPES_769;
use mcrs_minecraft_nbt::Budget;
use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol_clientbound::packet_ids::v770::play_clientbound as newer;
use mcrs_minecraft_protocol_serverbound::packet_ids::v769::play_serverbound as older;
use mcrs_minecraft_protocol_translation_core::HolderId;

use crate::run::{NEWER, OLDER, Run, Values, creative, encoded, holder, id, item, stack, var};

fn id_set(protocol: i32, registry: &str, keys: &[&str]) -> Vec<u8> {
    let mut set = var(i32::try_from(keys.len()).unwrap() + 1);
    set.extend(keys.iter().flat_map(|key| var(id(protocol, registry, key))));
    set
}

fn modifiers(protocol: i32, group: i32) -> Vec<u8> {
    [
        var(1),
        var(id(protocol, "attribute", "armor")),
        encoded(("minecraft:m", 2.0f64)),
        var(0),
        var(group),
    ]
    .concat()
}

fn predicate(blocks: Vec<u8>, state: [&str; 2]) -> Vec<u8> {
    [
        vec![1],
        blocks,
        vec![1, 1],
        encoded(state[0]),
        vec![1],
        encoded(state[1]),
        vec![0],
    ]
    .concat()
}

fn text() -> Vec<u8> {
    encoded(NbtTag::String("t".to_string()))
}

fn compound(entries: &[(&str, &str)]) -> Vec<u8> {
    let mut state = NbtCompound::new();
    for (key, value) in entries {
        state.put_string(key, (*value).to_string());
    }
    encoded(NbtTag::Compound(state))
}

fn trim(older: bool) -> Vec<u8> {
    let ingredient = |key| if older { item(OLDER, key) } else { Vec::new() };
    [
        var(0),
        encoded("gold"),
        ingredient("gold_ingot"),
        var(1),
        encoded(("minecraft:iron", "x")),
        text(),
        var(0),
        encoded("minecraft:wild"),
        ingredient("wild_armor_trim_smithing_template"),
        text(),
        vec![1],
    ]
    .concat()
}

fn tool(protocol: i32, blocks: &[&str]) -> Vec<u8> {
    [
        var(1),
        id_set(protocol, "block", blocks),
        vec![0, 1, 1],
        encoded(1.5f32),
        var(1),
    ]
    .concat()
}

fn equippable(protocol: i32, slot: i32, sound: Vec<u8>) -> Vec<u8> {
    [
        var(slot),
        sound,
        vec![0, 0, 1],
        id_set(protocol, "entity_type", &["cow"]),
        vec![1, 1, 1],
    ]
    .concat()
}

fn with(value: Vec<u8>, tail: &[u8]) -> Vec<u8> {
    [value, tail.to_vec()].concat()
}

struct Case {
    component: &'static str,
    newer: Vec<u8>,
    older: Vec<u8>,
}

fn case(component: &'static str, newer: Vec<u8>, older: Vec<u8>) -> Case {
    Case {
        component,
        newer,
        older,
    }
}

fn round_trips() -> Vec<Case> {
    let levels = [var(1), var(3), var(5)].concat();
    let song = [vec![0], encoded("minecraft:ward")].concat();
    let blocks = |protocol| id_set(protocol, "block", &["creaking_heart"]);
    let inner = |protocol, tail: &[u8]| {
        stack(
            protocol,
            "stick",
            &vec![("enchantments", with(levels.clone(), tail))],
            &[],
        )
    };
    vec![
        case("unbreakable", vec![], vec![1]),
        case("enchantments", levels.clone(), with(levels.clone(), &[1])),
        case(
            "stored_enchantments",
            levels.clone(),
            with(levels.clone(), &[1]),
        ),
        case(
            "can_place_on",
            [
                var(1),
                predicate(blocks(NEWER), ["creaking_heart_state", "awake"]),
                vec![0, 0],
            ]
            .concat(),
            [
                var(1),
                predicate(blocks(OLDER), ["active", "true"]),
                vec![1],
            ]
            .concat(),
        ),
        case(
            "attribute_modifiers",
            modifiers(NEWER, 6),
            with(modifiers(OLDER, 6), &[1]),
        ),
        case("dyed_color", encoded(7i32), encoded((7i32, true))),
        case("trim", trim(false), with(trim(true), &[1])),
        case("jukebox_playable", song.clone(), with(song.clone(), &[1])),
        case(
            "tool",
            with(tool(NEWER, &["stone"]), &[1]),
            tool(OLDER, &["stone"]),
        ),
        case(
            "equippable",
            with(
                equippable(NEWER, 6, holder(NEWER, "entity.horse.saddle")),
                &[0],
            ),
            equippable(OLDER, 6, holder(OLDER, "entity.horse.saddle")),
        ),
        case("instrument", [vec![1], var(3)].concat(), var(3)),
        case(
            "block_state",
            [var(1), encoded(("creaking_heart_state", "uprooted"))].concat(),
            [var(1), encoded(("active", "false"))].concat(),
        ),
        case(
            "debug_stick_state",
            compound(&[("minecraft:creaking_heart", "creaking_heart_state")]),
            compound(&[("minecraft:creaking_heart", "active")]),
        ),
        case("use_remainder", inner(NEWER, &[]), inner(OLDER, &[1])),
        case(
            "charged_projectiles",
            [var(1), inner(NEWER, &[])].concat(),
            [var(1), inner(OLDER, &[1])].concat(),
        ),
        case(
            "bundle_contents",
            [var(1), inner(NEWER, &[])].concat(),
            [var(1), inner(OLDER, &[1])].concat(),
        ),
        case(
            "container",
            [var(2), var(0), inner(NEWER, &[])].concat(),
            [var(2), var(0), inner(OLDER, &[1])].concat(),
        ),
    ]
}

#[test]
fn a_changed_component_takes_the_form_of_the_other_release() {
    for row in round_trips() {
        let newer_values = vec![(row.component, row.newer)];
        let older_values = vec![(row.component, row.older)];
        let mut run = Run::new();
        assert_eq!(
            run.send(
                false,
                newer::SET_CURSOR_ITEM,
                &stack(NEWER, "stick", &newer_values, &[]),
            ),
            stack(OLDER, "stick", &older_values, &[]),
            "{} down",
            row.component
        );
        assert_eq!(run.session.counters.degraded, 0, "{}", row.component);
        assert_eq!(
            run.send(
                true,
                older::SET_CREATIVE_MODE_SLOT,
                &creative(OLDER, "stick", &older_values),
            ),
            creative(NEWER, "stick", &newer_values),
            "{} up",
            row.component
        );
        assert_eq!(run.session.counters.pruned, 0, "{}", row.component);
    }
}

#[test]
fn the_older_shapes_read_each_changed_form() {
    for row in round_trips() {
        let component = u16::try_from(id(OLDER, "data_component_type", row.component)).unwrap();
        let mut rest = row.older.as_slice();
        SHAPES_769
            .check(
                ComponentType(component),
                &mut rest,
                0,
                &mut Budget::default(),
            )
            .unwrap_or_else(|error| panic!("{}: {error:?}", row.component));
        assert_eq!(rest, &[0u8; 0][..], "{}", row.component);
    }
}

struct Down {
    name: &'static str,
    item: [&'static str; 2],
    newer: Values,
    newer_removals: &'static [&'static str],
    older: Values,
    older_removals: &'static [&'static str],
    degraded: u64,
}

fn down(name: &'static str, newer: Values, older: Values, degraded: u64) -> Down {
    Down {
        name,
        item: ["stick", "stick"],
        newer,
        newer_removals: &[],
        older,
        older_removals: &[],
        degraded,
    }
}

fn display(hides_all: bool, hidden: &[&str]) -> (&'static str, Vec<u8>) {
    let mut value = vec![u8::from(hides_all)];
    value.extend(var(i32::try_from(hidden.len()).unwrap()));
    value.extend(
        hidden
            .iter()
            .flat_map(|key| var(id(NEWER, "data_component_type", key))),
    );
    ("tooltip_display", value)
}

fn dyed(older: Option<bool>) -> (&'static str, Vec<u8>) {
    (
        "dyed_color",
        [encoded(7i32), older.map(encoded).unwrap_or_default()].concat(),
    )
}

fn hidden_tooltips() -> Vec<Down> {
    let sword = |key: &str, amount: f64, id: i32| {
        [
            var(self::id(OLDER, "attribute", key)),
            encoded(format!("minecraft:base_{key}").as_str()),
            encoded(amount),
            var(0),
            var(id),
        ]
        .concat()
    };
    let nested =
        |protocol, values: Values| [var(1), stack(protocol, "stick", &values, &[])].concat();
    vec![
        down(
            "tooltip before the flagged value",
            vec![display(false, &["dyed_color"]), dyed(None)],
            vec![dyed(Some(false))],
            0,
        ),
        down(
            "tooltip after the flagged value",
            vec![
                dyed(None),
                ("unbreakable", vec![]),
                display(false, &["dyed_color"]),
            ],
            vec![dyed(Some(false)), ("unbreakable", vec![1])],
            0,
        ),
        down(
            "the whole tooltip",
            vec![display(true, &["bees", "map_id", "damage"])],
            vec![
                ("hide_tooltip", vec![]),
                ("hide_additional_tooltip", vec![]),
            ],
            1,
        ),
        Down {
            item: ["diamond_sword", "diamond_sword"],
            ..down(
                "a hidden default",
                vec![display(false, &["attribute_modifiers", "enchantments"])],
                vec![(
                    "attribute_modifiers",
                    [
                        var(2),
                        sword("attack_damage", 6.0, 1),
                        sword("attack_speed", -2.400_000_095_367_431_6, 1),
                        vec![0],
                    ]
                    .concat(),
                )],
                0,
            )
        },
        Down {
            item: ["diamond_sword", "diamond_sword"],
            newer_removals: &["attribute_modifiers"],
            older_removals: &["attribute_modifiers"],
            ..down(
                "a removed default stays removed",
                vec![display(false, &["attribute_modifiers"])],
                vec![],
                0,
            )
        },
        Down {
            item: ["blue_egg", "egg"],
            newer_removals: &["break_sound", "lore", "tooltip_display"],
            older_removals: &["lore"],
            ..down(
                "a new component",
                vec![
                    ("weapon", [var(1), encoded(0.0f32)].concat()),
                    ("damage", var(4)),
                ],
                vec![("damage", var(4))],
                2,
            )
        },
        down(
            "a nested stack has its own tooltip",
            vec![
                (
                    "bundle_contents",
                    nested(NEWER, vec![dyed(None), display(false, &["dyed_color"])]),
                ),
                dyed(None),
            ],
            vec![
                ("bundle_contents", nested(OLDER, vec![dyed(Some(false))])),
                dyed(Some(true)),
            ],
            0,
        ),
    ]
}

fn lost_components() -> Vec<Down> {
    vec![
        down(
            "repeated blocks",
            vec![(
                "tool",
                with(
                    tool(NEWER, &["short_dry_grass", "tall_dry_grass", "stone"]),
                    &[1],
                ),
            )],
            vec![("tool", tool(OLDER, &["short_grass", "stone"]))],
            0,
        ),
        down(
            "a saddle",
            vec![
                (
                    "equippable",
                    with(
                        equippable(NEWER, 7, holder(NEWER, "entity.horse.saddle")),
                        &[1],
                    ),
                ),
                ("attribute_modifiers", modifiers(NEWER, 10)),
            ],
            vec![("attribute_modifiers", with(modifiers(OLDER, 9), &[1]))],
            2,
        ),
        down(
            "an instrument that the client does not know",
            vec![("instrument", [vec![0], encoded("a:b")].concat())],
            vec![],
            1,
        ),
        down(
            "an instrument by its key",
            vec![(
                "instrument",
                [vec![0], encoded("minecraft:ponder_goat_horn")].concat(),
            )],
            vec![("instrument", var(5))],
            0,
        ),
        down(
            "a debug stick of a new block",
            vec![(
                "debug_stick_state",
                compound(&[
                    ("minecraft:leaf_litter", "facing"),
                    ("minecraft:vine", "up"),
                ]),
            )],
            vec![("debug_stick_state", compound(&[("minecraft:vine", "up")]))],
            1,
        ),
        down(
            "the added lists of a predicate",
            vec![(
                "can_break",
                [
                    vec![1, 0, 0, 0, 1],
                    var(id(NEWER, "data_component_type", "damage")),
                    var(4),
                    vec![1],
                    var(0),
                    compound(&[]),
                ]
                .concat(),
            )],
            vec![("can_break", vec![1, 0, 0, 0, 1])],
            2,
        ),
        down(
            "new sounds",
            vec![(
                "equippable",
                with(
                    equippable(NEWER, 6, holder(NEWER, "block.iron.break")),
                    &[0],
                ),
            )],
            vec![(
                "equippable",
                equippable(OLDER, 6, holder(OLDER, "block.metal.break")),
            )],
            0,
        ),
    ]
}

#[test]
fn a_stack_loses_what_the_older_release_lacks() {
    for row in hidden_tooltips().into_iter().chain(lost_components()) {
        let mut run = Run::new();
        run.session
            .registries
            .writer
            .edit()
            .own()
            .holder_ids
            .extend([HolderId {
                registry: "minecraft:instrument",
                key: "minecraft:ponder_goat_horn",
                id: 4,
            }])
            .unwrap();
        assert_eq!(
            run.send(
                false,
                newer::SET_CURSOR_ITEM,
                &stack(NEWER, row.item[0], &row.newer, row.newer_removals),
            ),
            stack(OLDER, row.item[1], &row.older, row.older_removals),
            "{}",
            row.name
        );
        assert_eq!(run.session.counters.degraded, row.degraded, "{}", row.name);
    }
}

#[test]
fn a_creative_stack_gets_one_tooltip_display() {
    let additional = [
        "map_id",
        "charged_projectiles",
        "bundle_contents",
        "potion_contents",
        "written_book_content",
        "block_entity_data",
        "instrument",
        "firework_explosion",
        "fireworks",
        "banner_patterns",
        "pot_decorations",
        "container",
        "block_state",
        "bees",
        "container_loot",
        "tropical_fish/pattern",
        "painting/variant",
    ];
    let rows: [(Values, Values); 4] = [
        (
            vec![("hide_tooltip", vec![]), dyed(Some(true))],
            vec![display(true, &[]), dyed(None)],
        ),
        (
            vec![("hide_additional_tooltip", vec![])],
            vec![display(false, &additional)],
        ),
        (
            vec![("unbreakable", vec![0]), dyed(Some(false))],
            vec![
                display(false, &["unbreakable", "dyed_color"]),
                ("unbreakable", vec![]),
                dyed(None),
            ],
        ),
        (
            vec![(
                "equippable",
                equippable(OLDER, 6, holder(OLDER, "entity.wolf.howl")),
            )],
            vec![(
                "equippable",
                with(
                    equippable(
                        NEWER,
                        6,
                        [vec![0], encoded("minecraft:entity.wolf.howl"), vec![0]].concat(),
                    ),
                    &[0],
                ),
            )],
        ),
    ];
    for (older, newer) in rows {
        let mut run = Run::new();
        assert_eq!(
            run.send(
                true,
                older::SET_CREATIVE_MODE_SLOT,
                &creative(OLDER, "stick", &older),
            ),
            creative(NEWER, "stick", &newer),
            "{older:?}"
        );
        assert_eq!(run.session.counters.pruned, 0);
    }
}
