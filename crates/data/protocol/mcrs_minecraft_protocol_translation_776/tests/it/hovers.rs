use crate::components::{newer_id, older_id};
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_protocol::nbt::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol::{Decode, Encode, VarInt};
use mcrs_minecraft_protocol_clientbound::packet_ids::v776 as clientbound_v776;
use mcrs_minecraft_protocol_clientbound::packet_ids::v777 as clientbound_v777;
use mcrs_minecraft_protocol_translation_core::{Counters, Phase};

use crate::chunk::{entity_chunk, var_int};
use crate::driver::id;

use crate::clientbound::{component_of, item_of, run, run_in, string};

fn nbt(tag: &NbtTag) -> Vec<u8> {
    let mut out = Vec::new();
    tag.encode(&mut out).unwrap();
    out
}

fn literal(text: &str, children: &[(&str, NbtTag)]) -> NbtTag {
    let mut compound = NbtCompound::new();
    compound.insert("text", text.to_string());
    for (name, child) in children {
        compound.insert(*name, child.clone());
    }
    NbtTag::Compound(compound)
}

fn hovered(action: &str, fields: &[(&str, NbtTag)]) -> NbtTag {
    let mut hover = NbtCompound::new();
    hover.insert("action", action.to_string());
    for (name, field) in fields {
        hover.insert(*name, field.clone());
    }
    literal("x", &[("hover_event", NbtTag::Compound(hover))])
}

fn item(id: &str) -> NbtTag {
    hovered("show_item", &[("id", NbtTag::from(id))])
}

fn components(keys: &[&str]) -> NbtTag {
    let mut compound = NbtCompound::new();
    for key in keys {
        let value = if *key == "minecraft:rarity" {
            NbtTag::from("rare")
        } else {
            NbtTag::Compound(NbtCompound::new())
        };
        compound.insert(*key, value);
    }
    NbtTag::Compound(compound)
}

fn entity(id: &str, name: NbtTag) -> NbtTag {
    hovered(
        "show_entity",
        &[
            ("id", NbtTag::from(id)),
            ("uuid", NbtTag::from(vec![1, 2, 3, 4])),
            ("name", name),
        ],
    )
}

fn boat(id: &str, keys: &[&str]) -> NbtTag {
    hovered(
        "show_item",
        &[("id", NbtTag::from(id)), ("components", components(keys))],
    )
}

fn teleporting(flag: Option<i8>) -> NbtTag {
    let mut effect = NbtCompound::new();
    effect.insert("type", "minecraft:teleport_randomly".to_string());
    if let Some(flag) = flag {
        effect.insert("directional_particles", NbtTag::Byte(flag));
    }
    let mut consumable = NbtCompound::new();
    consumable.insert(
        "on_consume_effects",
        NbtTag::from(vec![NbtTag::Compound(effect)]),
    );
    let mut components = NbtCompound::new();
    components.insert("minecraft:consumable", NbtTag::Compound(consumable));
    hovered(
        "show_item",
        &[
            ("id", NbtTag::from("minecraft:apple")),
            ("components", NbtTag::Compound(components)),
        ],
    )
}

fn nested(id: &str) -> NbtTag {
    literal(
        "minecraft:red_cushion",
        &[(
            "extra",
            NbtTag::from(vec![hovered("show_text", &[("value", item(id))])]),
        )],
    )
}

fn dialog(id: &str) -> NbtTag {
    let mut stack = NbtCompound::new();
    stack.insert("id", id.to_string());
    let mut element = NbtCompound::new();
    element.insert("type", "minecraft:item".to_string());
    element.insert("item", NbtTag::Compound(stack));
    let mut dialog = NbtCompound::new();
    dialog.insert("type", "minecraft:notice".to_string());
    dialog.insert("title", item(id));
    dialog.insert("body", NbtTag::from(vec![NbtTag::Compound(element)]));
    NbtTag::Compound(dialog)
}

fn with_body(body: Vec<NbtTag>) -> NbtTag {
    let mut tag = dialog("minecraft:stone");
    if let NbtTag::Compound(dialog) = &mut tag {
        dialog.insert("body", NbtTag::from(body));
    }
    tag
}

fn uncountable_item() -> NbtTag {
    let mut stack = NbtCompound::new();
    stack.insert("id", "minecraft:stone".to_string());
    stack.insert("count", "many".to_string());
    let mut element = NbtCompound::new();
    element.insert("type", "minecraft:item".to_string());
    element.insert("item", NbtTag::Compound(stack));
    NbtTag::Compound(element)
}

fn clicked(id: &str) -> NbtTag {
    let mut click = NbtCompound::new();
    click.insert("action", "show_dialog".to_string());
    click.insert("dialog", dialog(id));
    literal("x", &[("click_event", NbtTag::Compound(click))])
}

fn chat(text: &NbtTag) -> Vec<u8> {
    [nbt(text), vec![0]].concat()
}

fn play(source: i32, target: i32) -> (Phase, i32, i32) {
    (Phase::Game, source, target)
}

type HoverRow = ((Phase, i32, i32), Vec<u8>, Vec<u8>, u64);

fn effect_rows(system: (Phase, i32, i32)) -> [HoverRow; 2] {
    [(Some(1), 0), (Some(0), 1)].map(|(flag, dropped)| {
        let sent = chat(&teleporting(flag));
        (system, sent, chat(&teleporting(None)), dropped)
    })
}

fn dialog_rows() -> [HoverRow; 7] {
    let system = play(
        clientbound_v777::play_clientbound::SYSTEM_CHAT,
        clientbound_v776::play_clientbound::SYSTEM_CHAT,
    );
    let shown = play(
        clientbound_v777::play_clientbound::SHOW_DIALOG,
        clientbound_v776::play_clientbound::SHOW_DIALOG,
    );
    let configured = (
        Phase::Configuration,
        clientbound_v777::configuration_clientbound::SHOW_DIALOG,
        clientbound_v776::configuration_clientbound::SHOW_DIALOG,
    );
    let disconnect = (
        Phase::Configuration,
        clientbound_v777::configuration_clientbound::DISCONNECT,
        clientbound_v776::configuration_clientbound::DISCONNECT,
    );
    [
        (
            system,
            chat(&boat(
                "minecraft:wheat_seeds",
                &[
                    "!minecraft:compostable",
                    "!minecraft:waxed",
                    "minecraft:rarity",
                ],
            )),
            chat(&boat("minecraft:wheat_seeds", &["minecraft:rarity"])),
            1,
        ),
        (
            system,
            chat(&boat("minecraft:stone", &["!minecraft:compostable"])),
            chat(&boat("minecraft:stone", &[])),
            0,
        ),
        (
            system,
            chat(&clicked("minecraft:red_cushion")),
            chat(&clicked("minecraft:red_carpet")),
            0,
        ),
        (
            shown,
            [var_int(0), nbt(&dialog("minecraft:red_cushion"))].concat(),
            [var_int(0), nbt(&dialog("minecraft:red_carpet"))].concat(),
            0,
        ),
        (
            configured,
            nbt(&dialog("minecraft:red_cushion")),
            nbt(&dialog("minecraft:red_carpet")),
            0,
        ),
        (
            configured,
            nbt(&with_body(vec![uncountable_item()])),
            nbt(&with_body(Vec::new())),
            1,
        ),
        (
            disconnect,
            nbt(&item("minecraft:red_cushion")),
            nbt(&item("minecraft:red_carpet")),
            0,
        ),
    ]
}

fn named(text: &NbtTag) -> Vec<u8> {
    [
        var_int(4),
        vec![2],
        var_int(6),
        vec![1],
        nbt(text),
        vec![0xFF],
    ]
    .concat()
}

#[test]
fn a_hover_maps_its_item_and_entity_keys_by_field() {
    let stone = id(777, "minecraft:item", "minecraft:stone");
    let name = (
        i32::from(newer_id(DataComponentType::CustomName)),
        i32::from(older_id(DataComponentType::CustomName)),
    );
    let stack = |text: &NbtTag, component: i32| {
        let head = [var_int(1), var_int(stone), var_int(1), var_int(0)];
        [head.concat(), var_int(component), nbt(text)].concat()
    };
    let system = play(
        clientbound_v777::play_clientbound::SYSTEM_CHAT,
        clientbound_v776::play_clientbound::SYSTEM_CHAT,
    );
    let data = play(
        clientbound_v777::play_clientbound::SET_ENTITY_DATA,
        clientbound_v776::play_clientbound::SET_ENTITY_DATA,
    );
    let cursor = play(
        clientbound_v777::play_clientbound::SET_CURSOR_ITEM,
        clientbound_v776::play_clientbound::SET_CURSOR_ITEM,
    );
    let table = [
        (
            system,
            chat(&item("minecraft:red_cushion")),
            chat(&item("minecraft:red_carpet")),
            0,
        ),
        (
            system,
            chat(&item("minecraft:shelf_mushroom")),
            chat(&item("minecraft:cocoa_beans")),
            0,
        ),
        (
            system,
            chat(&entity("minecraft:cushion", item("minecraft:red_cushion"))),
            chat(&entity(
                "minecraft:interaction",
                item("minecraft:red_carpet"),
            )),
            0,
        ),
        (
            system,
            chat(&entity("cushion", NbtTag::from("c"))),
            chat(&entity("minecraft:interaction", NbtTag::from("c"))),
            0,
        ),
        (
            system,
            chat(&boat(
                "minecraft:poplar_boat",
                &[
                    "minecraft:waxed",
                    "!minecraft:attack_animation",
                    "minecraft:rarity",
                ],
            )),
            chat(&boat(
                "minecraft:pale_oak_boat",
                &["!minecraft:swing_animation", "minecraft:rarity"],
            )),
            1,
        ),
        (
            system,
            chat(&nested("minecraft:red_cushion")),
            chat(&nested("minecraft:red_carpet")),
            0,
        ),
        (
            data,
            named(&item("minecraft:red_cushion")),
            named(&item("minecraft:red_carpet")),
            0,
        ),
        (
            cursor,
            stack(&item("minecraft:red_cushion"), name.0),
            stack(&item("minecraft:red_carpet"), name.1),
            0,
        ),
        (
            cursor,
            stack(&boat("minecraft:poplar_boat", &["minecraft:waxed"]), name.0),
            stack(&boat("minecraft:pale_oak_boat", &[]), name.1),
            1,
        ),
    ];
    let rows = table
        .into_iter()
        .chain(effect_rows(system))
        .chain(dialog_rows());
    for ((phase, source, target), body, expected, dropped) in rows {
        let (records, counted) = run_in(phase, source, &body);
        assert_eq!(records, vec![(target, expected)], "{source}");
        assert_eq!(counted.degraded, dropped, "{source}");
    }
}

fn plain() -> Vec<u8> {
    nbt(&literal("t", &[]))
}

fn item_in(protocol: i32, key: &str) -> Vec<u8> {
    var_int(item_of(protocol, key))
}

fn menu(protocol: i32) -> Vec<u8> {
    var_int(id(protocol, "minecraft:menu", "minecraft:generic_9x1"))
}

fn lore(protocol: i32) -> Vec<u8> {
    let component = id(protocol, "minecraft:data_component_type", "minecraft:lore");
    let head = [
        var_int(1),
        item_in(protocol, "stone"),
        var_int(1),
        var_int(0),
    ];
    [head.concat(), var_int(component), var_int(1)].concat()
}

fn book(protocol: i32) -> Vec<u8> {
    let component = id(
        protocol,
        "minecraft:data_component_type",
        "minecraft:written_book_content",
    );
    let head = [
        var_int(1),
        item_in(protocol, "written_book"),
        var_int(1),
        var_int(0),
    ];
    let fields = [string("t"), vec![0], string("a"), var_int(0), var_int(1)];
    [head.concat(), var_int(component), fields.concat()].concat()
}

fn icon(protocol: i32) -> Vec<u8> {
    [
        item_in(protocol, "apple"),
        var_int(1),
        var_int(0),
        var_int(0),
        var_int(0),
    ]
    .concat()
}

fn player_entry() -> Vec<u8> {
    [
        vec![2; 16],
        string("p"),
        var_int(1),
        string("textures"),
        string("v"),
        vec![1],
        string("s"),
        vec![1],
        vec![3; 16],
        vec![0; 8],
        var_int(2),
        vec![4; 2],
        var_int(3),
        vec![5; 3],
        var_int(1),
        vec![1],
        var_int(40),
    ]
    .concat()
}

type LayoutRow = (i32, i32, (Vec<u8>, Vec<u8>), (Vec<u8>, Vec<u8>));

fn list_and_inline_rows(signed: &[Vec<u8>]) -> [LayoutRow; 6] {
    let same = |bytes: Vec<u8>| (bytes.clone(), bytes);
    let entry = player_entry();
    let decoration = |protocol| {
        let kind = id(
            protocol,
            "minecraft:map_decoration_type",
            "minecraft:player_off_map",
        );
        [var_int(kind), vec![1, 2, 3]].concat()
    };
    let map = |protocol| {
        let decoration = decoration(protocol);
        let decorations = [var_int(2), decoration.clone(), vec![0], decoration, vec![1]];
        [var_int(5), vec![0, 0, 1], decorations.concat()].concat()
    };
    let inline_chat = [
        var_int(0),
        string("chat.type.text"),
        var_int(2),
        var_int(0),
        var_int(1),
        plain(),
        string("chat.type.text.narrate"),
        var_int(0),
    ];
    [
        (
            clientbound_v777::play_clientbound::PLAYER_INFO_UPDATE,
            clientbound_v776::play_clientbound::PLAYER_INFO_UPDATE,
            same(
                [
                    vec![0xFF],
                    var_int(2),
                    entry.clone(),
                    vec![0],
                    var_int(1),
                    vec![0],
                    entry,
                    vec![1],
                ]
                .concat(),
            ),
            same([var_int(1), vec![0]].concat()),
        ),
        (
            clientbound_v777::play_clientbound::COMMAND_SUGGESTIONS,
            clientbound_v776::play_clientbound::COMMAND_SUGGESTIONS,
            same(
                [
                    var_int(1),
                    var_int(2),
                    var_int(3),
                    var_int(2),
                    string("a"),
                    vec![0],
                    string("b"),
                    vec![1],
                ]
                .concat(),
            ),
            same(vec![]),
        ),
        (
            clientbound_v777::play_clientbound::SERVER_LINKS,
            clientbound_v776::play_clientbound::SERVER_LINKS,
            same(
                [
                    var_int(2),
                    vec![1],
                    var_int(9),
                    string("https://a"),
                    vec![0],
                ]
                .concat(),
            ),
            same(string("https://b")),
        ),
        (
            clientbound_v777::play_clientbound::MAP_ITEM_DATA,
            clientbound_v776::play_clientbound::MAP_ITEM_DATA,
            (map(777), map(776)),
            same(vec![0]),
        ),
        (
            clientbound_v777::play_clientbound::DISGUISED_CHAT,
            clientbound_v776::play_clientbound::DISGUISED_CHAT,
            same([plain(), inline_chat.concat()].concat()),
            same([plain(), vec![0]].concat()),
        ),
        (
            clientbound_v777::play_clientbound::PLAYER_CHAT,
            clientbound_v776::play_clientbound::PLAYER_CHAT,
            same([&signed[..9], &inline_chat[..]].concat().concat()),
            same([plain(), vec![0]].concat()),
        ),
    ]
}

#[test]
fn each_status_and_score_text_maps_its_hover() {
    let pack = [
        vec![7; 16],
        string("https://p"),
        string("h"),
        vec![0],
        vec![1],
    ]
    .concat();
    let score = [string("b"), string("o"), var_int(300)].concat();
    let rows = [
        (
            play(
                clientbound_v777::play_clientbound::BOSS_EVENT,
                clientbound_v776::play_clientbound::BOSS_EVENT,
            ),
            [vec![7; 16], var_int(0)].concat(),
            [vec![0; 4], vec![6, 0, 0]].concat(),
        ),
        (
            play(
                clientbound_v777::play_clientbound::SET_OBJECTIVE,
                clientbound_v776::play_clientbound::SET_OBJECTIVE,
            ),
            [
                string("o"),
                vec![2],
                plain(),
                var_int(1),
                vec![1],
                var_int(1),
            ]
            .concat(),
            vec![],
        ),
        (
            play(
                clientbound_v777::play_clientbound::SET_SCORE,
                clientbound_v776::play_clientbound::SET_SCORE,
            ),
            [score.clone(), vec![1]].concat(),
            [vec![1], var_int(2), plain()].concat(),
        ),
        (
            play(
                clientbound_v777::play_clientbound::SET_SCORE,
                clientbound_v776::play_clientbound::SET_SCORE,
            ),
            [score, vec![0, 1], var_int(2)].concat(),
            vec![],
        ),
        (
            play(
                clientbound_v777::play_clientbound::SERVER_DATA,
                clientbound_v776::play_clientbound::SERVER_DATA,
            ),
            vec![],
            vec![0],
        ),
        (
            play(
                clientbound_v777::play_clientbound::TEST_INSTANCE_BLOCK_STATUS,
                clientbound_v776::play_clientbound::TEST_INSTANCE_BLOCK_STATUS,
            ),
            vec![],
            [vec![1], var_int(300), var_int(-1), var_int(5)].concat(),
        ),
        (
            play(
                clientbound_v777::play_clientbound::RESOURCE_PACK_PUSH,
                clientbound_v776::play_clientbound::RESOURCE_PACK_PUSH,
            ),
            pack.clone(),
            vec![],
        ),
        (
            (
                Phase::Configuration,
                clientbound_v777::configuration_clientbound::RESOURCE_PACK_PUSH,
                clientbound_v776::configuration_clientbound::RESOURCE_PACK_PUSH,
            ),
            pack,
            vec![],
        ),
    ];
    let (old, new) = (
        nbt(&item("minecraft:red_cushion")),
        nbt(&item("minecraft:red_carpet")),
    );
    for ((phase, source, target), before, after) in rows {
        let (records, counters) = run_in(phase, source, &[&before[..], &old, &after].concat());
        let expected = [&before[..], &new, &after].concat();
        assert_eq!(records, vec![(target, expected)], "{source}");
        assert_eq!(counters, Counters::default(), "{source}");
    }
}

#[test]
fn the_last_text_of_each_layout_maps_its_hover() {
    let same = |bytes: Vec<u8>| (bytes.clone(), bytes);
    let position = [1.5f32.to_be_bytes(), 2.5f32.to_be_bytes()].concat();
    let tail = [var_int(1), var_int(1), string("c"), vec![0]].concat();
    let advancement_after = (
        [
            icon(777),
            vec![0; 4],
            tail.clone(),
            position.clone(),
            vec![0; 3],
        ]
        .concat(),
        [icon(776), vec![0; 4], position, tail, vec![0; 3]].concat(),
    );
    let signed = [
        var_int(3),
        vec![1; 16],
        var_int(0),
        vec![0],
        string("hi"),
        vec![0; 16],
        var_int(0),
        vec![0],
        var_int(0),
        var_int(1),
    ];
    let packets = [
        (
            clientbound_v777::play_clientbound::SET_PLAYER_TEAM,
            clientbound_v776::play_clientbound::SET_PLAYER_TEAM,
            same([string("t"), vec![0], plain(), plain()].concat()),
            same([var_int(0), var_int(0), vec![0], vec![0], var_int(0)].concat()),
        ),
        (
            clientbound_v777::play_clientbound::DISGUISED_CHAT,
            clientbound_v776::play_clientbound::DISGUISED_CHAT,
            same([plain(), var_int(1), plain(), vec![1]].concat()),
            same(vec![]),
        ),
        (
            clientbound_v777::play_clientbound::PLAYER_CHAT,
            clientbound_v776::play_clientbound::PLAYER_CHAT,
            same(signed.concat()),
            same(vec![0]),
        ),
        (
            clientbound_v777::play_clientbound::TAB_LIST,
            clientbound_v776::play_clientbound::TAB_LIST,
            same(plain()),
            same(vec![]),
        ),
        (
            clientbound_v777::play_clientbound::PLAYER_COMBAT_KILL,
            clientbound_v776::play_clientbound::PLAYER_COMBAT_KILL,
            same(var_int(5)),
            same(vec![]),
        ),
        (
            clientbound_v777::play_clientbound::OPEN_SCREEN,
            clientbound_v776::play_clientbound::OPEN_SCREEN,
            (
                [var_int(3), menu(777)].concat(),
                [var_int(3), menu(776)].concat(),
            ),
            same(vec![]),
        ),
        (
            clientbound_v777::play_clientbound::UPDATE_ADVANCEMENTS,
            clientbound_v776::play_clientbound::UPDATE_ADVANCEMENTS,
            same([vec![0], var_int(1), string("a:b"), vec![0, 1], plain()].concat()),
            advancement_after,
        ),
        (
            clientbound_v777::play_clientbound::SET_CURSOR_ITEM,
            clientbound_v776::play_clientbound::SET_CURSOR_ITEM,
            (lore(777), lore(776)),
            same(vec![]),
        ),
        (
            clientbound_v777::play_clientbound::SET_CURSOR_ITEM,
            clientbound_v776::play_clientbound::SET_CURSOR_ITEM,
            (book(777), book(776)),
            same(vec![0, 0]),
        ),
    ];
    let (old, new) = (
        nbt(&item("minecraft:red_cushion")),
        nbt(&item("minecraft:red_carpet")),
    );
    for (source, target, before, after) in packets.into_iter().chain(list_and_inline_rows(&signed))
    {
        let body = [before.0, old.clone(), after.0].concat();
        let (records, dropped) = run(source, &body);
        let expected = [before.1, new.clone(), after.1].concat();
        assert_eq!(records, vec![(target, expected)], "{source}");
        assert_eq!(dropped.dropped, 0, "{source}");
    }
}

fn held_boat(id: &str, components: &[(&str, NbtTag)]) -> NbtTag {
    let mut keyed = NbtCompound::new();
    for (key, value) in components {
        keyed.insert(*key, value.clone());
    }
    let mut stack = NbtCompound::new();
    stack.insert("id", id.to_string());
    stack.insert("count", 1);
    stack.insert("components", NbtTag::Compound(keyed));
    NbtTag::Compound(stack)
}

fn put_texts(block: &mut NbtCompound, text: &str) {
    let text = NbtTag::from(text);
    block.insert("CustomName", text.clone());
    let mut side = NbtCompound::new();
    side.insert("messages", NbtTag::from(vec![text.clone()]));
    side.insert("filtered_messages", NbtTag::from(vec![text]));
    block.insert("front_text", NbtTag::Compound(side));
}

#[test]
fn a_stack_in_block_entity_or_entity_nbt_loses_its_26_3_component_keys() {
    let rare = || NbtTag::from("rare");
    let empty = || NbtTag::Compound(NbtCompound::new());
    let source = held_boat(
        "minecraft:poplar_boat",
        &[
            ("minecraft:waxed", empty()),
            ("!minecraft:attack_animation", empty()),
            ("minecraft:rarity", rare()),
        ],
    );
    let target = held_boat(
        "minecraft:pale_oak_boat",
        &[
            ("!minecraft:swing_animation", empty()),
            ("minecraft:rarity", rare()),
        ],
    );
    let chest = |stack: &NbtTag| {
        let mut compound = NbtCompound::new();
        compound.insert("Items", NbtTag::from(vec![stack.clone()]));
        put_texts(&mut compound, "minecraft:poplar_boat");
        compound
    };
    let stand = |stack: &NbtTag| {
        let mut equipment = NbtCompound::new();
        equipment.insert("mainhand", stack.clone());
        let mut compound = NbtCompound::new();
        compound.insert("equipment", NbtTag::Compound(equipment));
        compound
    };
    let typed = |registry: &str, key: &str, data: NbtCompound| {
        [
            var_int(id(777, registry, key)),
            nbt(&NbtTag::Compound(data)),
        ]
        .concat()
    };
    let cursor = |kind: &str, value: Vec<u8>| {
        let head = [
            var_int(1),
            var_int(item_of(777, "stone")),
            var_int(1),
            var_int(0),
        ];
        [head.concat(), var_int(component_of(777, kind)), value].concat()
    };
    let table = [
        (
            clientbound_v777::play_clientbound::BLOCK_ENTITY_DATA,
            [
                vec![0; 8],
                var_int(7),
                nbt(&NbtTag::Compound(chest(&source))),
            ]
            .concat(),
            chest(&target),
        ),
        (
            clientbound_v777::play_clientbound::LEVEL_CHUNK_WITH_LIGHT,
            entity_chunk(&chest(&source)),
            chest(&target),
        ),
        (
            clientbound_v777::play_clientbound::SET_CURSOR_ITEM,
            cursor(
                "block_entity_data",
                typed(
                    "minecraft:block_entity_type",
                    "minecraft:chest",
                    chest(&source),
                ),
            ),
            chest(&target),
        ),
        (
            clientbound_v777::play_clientbound::SET_CURSOR_ITEM,
            cursor(
                "entity_data",
                typed(
                    "minecraft:entity_type",
                    "minecraft:armor_stand",
                    stand(&source),
                ),
            ),
            stand(&target),
        ),
    ];
    for (packet, body, want) in table {
        let (records, dropped) = run(packet, &body);
        let [(_, translated)] = records.as_slice() else {
            panic!("one record for {packet}");
        };
        let want = nbt(&NbtTag::Compound(want));
        assert!(
            translated.windows(want.len()).any(|window| window == want),
            "packet {packet}"
        );
        assert_eq!(dropped.degraded, 1, "packet {packet}");
    }
}

fn json_text(item: &str, entity: &str, components: &str) -> String {
    format!(
        r#"{{"text":"x","extra":[{{"text":"y","hover_event":{{"action":"show_entity","id":"{entity}","uuid":[1,2,3,4]}}}}],"hover_event":{{"action":"show_item","id":"{item}","components":{{{components}}}}}}}"#
    )
}

#[test]
fn a_login_disconnect_maps_the_hovers_of_its_json_text() {
    let source = json_text(
        "minecraft:red_cushion",
        "minecraft:cushion",
        r#""minecraft:waxed":{},"minecraft:rarity":"rare""#,
    );
    let escaped = source.replace("hover_event", r"hover\u005fevent");
    let expected = json_text(
        "minecraft:red_carpet",
        "minecraft:interaction",
        r#""minecraft:rarity":"rare""#,
    );
    let table = [
        (source, Some(expected.clone()), 1),
        (escaped, Some(expected), 1),
        (r#""hover_event""#.to_string(), None, 0),
        (r#"["a",{"text":"b"}]"#.to_string(), None, 0),
    ];
    for (source, expected, degraded) in table {
        let (records, dropped) = run_in(
            Phase::Login,
            clientbound_v777::login_clientbound::LOGIN_DISCONNECT,
            &string(&source),
        );
        let translated = records
            .iter()
            .map(|(id, body)| {
                let mut json = body.as_slice();
                VarInt::decode(&mut json).unwrap();
                (*id, String::from_utf8(json.to_vec()).unwrap())
            })
            .collect::<Vec<_>>();
        let expected = expected
            .map(|json| (clientbound_v776::login_clientbound::LOGIN_DISCONNECT, json))
            .into_iter()
            .collect::<Vec<_>>();
        assert_eq!(translated, expected, "{source}");
        assert_eq!(dropped.degraded, degraded, "{source}");
    }
}
