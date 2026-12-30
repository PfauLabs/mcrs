use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::nbt::nbt_tag::NbtTag;
use mcrs_minecraft_protocol_clientbound::packet_ids::v770::play_clientbound::SET_CURSOR_ITEM;
use mcrs_minecraft_registry_fixtures::sorted;

use crate::run::{NEWER, OLDER, Run, chat, creative_value, encoded, stack, tag};

struct Case {
    item: &'static str,
    newer: String,
    older: String,
    lost: u64,
}

fn same(newer: impl Into<String>, older: impl Into<String>) -> Case {
    lossy(newer, older, 0)
}

fn lossy(newer: impl Into<String>, older: impl Into<String>, lost: u64) -> Case {
    Case {
        item: "minecraft:stick",
        newer: newer.into(),
        older: older.into(),
        lost,
    }
}

fn newer_hover(item: &str, components: &str) -> String {
    r#"{"text": "t", "hover_event": {
        "action": "show_item", "id": "ITEM", "count": 1, "components": $
    }}"#
    .replace("ITEM", item)
    .replace('$', components)
}

fn older_hover(item: &str, components: &str) -> String {
    r#"{"text": "t", "hoverEvent": {"action": "show_item", "contents": {
        "id": "ITEM", "count": 1, "components": $
    }}}"#
        .replace("ITEM", item)
        .replace('$', components)
}

fn text_rows() -> Vec<Case> {
    let clicked = r#"{"text": "n", "bold": true,
        "click_event": {"action": "suggest_command", "command": "a"}}"#;
    let older_clicked =
        r#"{"bold":true,"clickEvent":{"action":"suggest_command","value":"a"},"text":"n"}"#;
    let older_quoted = serde_json::to_string(older_clicked).unwrap();
    vec![
        same(
            r#"{"minecraft:custom_name": $, "minecraft:lore": ["a", $]}"#.replace('$', clicked),
            r#"{
                "minecraft:custom_name": $,
                "minecraft:lore": ["\"a\"", $]
            }"#
            .replace('$', &older_quoted),
        ),
        same(
            r#"{"minecraft:written_book_content": {
                "title": "t", "author": "a", "pages": [$, {"raw": $}]
            }}"#
            .replace('$', clicked),
            r#"{"minecraft:written_book_content": {
                "title": "t", "author": "a", "pages": [$, {"raw": $}]
            }}"#
            .replace('$', &older_quoted),
        ),
    ]
}

fn held_rows() -> Vec<Case> {
    vec![
        same(
            r#"{"minecraft:bundle_contents": [{
                "id": "minecraft:stick", "count": 1,
                "components": {"minecraft:dyed_color": 7}
            }]}"#,
            r#"{"minecraft:bundle_contents": [{
                "id": "minecraft:stick", "count": 1,
                "components": {"minecraft:dyed_color": {"rgb": 7}}
            }]}"#,
        ),
        same(
            r#"{"minecraft:container": [{"slot": 3, "item": {
                "id": "minecraft:stick", "count": 1,
                "components": {"minecraft:dyed_color": 7}
            }}]}"#,
            r#"{"minecraft:container": [{"slot": 3, "item": {
                "id": "minecraft:stick", "count": 1,
                "components": {"minecraft:dyed_color": {"rgb": 7}}
            }}]}"#,
        ),
        same(
            r#"{"minecraft:container": [{"slot": 0, "item": {
                "id": "minecraft:stick", "count": 1,
                "components": {"minecraft:lock": {
                    "predicates": {"minecraft:damage": {"durability": 3}}
                }}
            }}]}"#,
            r#"{"minecraft:container": [{"slot": 0, "item": {
                "id": "minecraft:stick", "count": 1,
                "components": {"minecraft:lock": {
                    "predicates": {"minecraft:damage": {"durability": 3}}
                }}
            }}]}"#,
        ),
        same(
            r#"{"minecraft:lock": {"components": {"minecraft:lock": {
                "predicates": {"minecraft:damage": {"durability": 3}}
            }}}}"#,
            r#"{"minecraft:lock": {"components": {"minecraft:lock": {
                "predicates": {"minecraft:damage": {"durability": 3}}
            }}}}"#,
        ),
    ]
}

fn shared() -> Vec<Case> {
    let modifier = |slot: &str| {
        r#"[{"type": "minecraft:armor", "id": "a:b", "amount": 1.5,
            "operation": "add_value", "slot": "$"}]"#
            .replace('$', slot)
    };
    let components = vec![
        same(
            r#"{"minecraft:debug_stick_state": {"minecraft:creaking_heart": "creaking_heart_state"}}"#,
            r#"{"minecraft:debug_stick_state": {"minecraft:creaking_heart": "active"}}"#,
        ),
        same(
            r#"{"minecraft:unbreakable": {}, "!minecraft:lore": {}}"#,
            r#"{"minecraft:unbreakable": {}, "!minecraft:lore": {}}"#,
        ),
        same(
            r#"{"minecraft:enchantments": {"minecraft:sharpness": 3}}"#,
            r#"{"minecraft:enchantments": {"levels": {"minecraft:sharpness": 3}}}"#,
        ),
        same(
            r#"{
                "minecraft:dyed_color": 7,
                "minecraft:tooltip_display": {
                    "hide_tooltip": true,
                    "hidden_components": ["minecraft:dyed_color"]
                }
            }"#,
            r#"{
                "minecraft:dyed_color": {"rgb": 7, "show_in_tooltip": false},
                "minecraft:hide_tooltip": {}
            }"#,
        ),
        same(
            r#"{"minecraft:attribute_modifiers": $}"#.replace('$', &modifier("body")),
            r#"{"minecraft:attribute_modifiers": {"modifiers": $}}"#
                .replace('$', &modifier("body")),
        ),
        same(
            r#"{"minecraft:jukebox_playable": "minecraft:cat"}"#,
            r#"{"minecraft:jukebox_playable": {"song": "minecraft:cat"}}"#,
        ),
        same(
            r#"{"minecraft:can_break": [
                {"blocks": "minecraft:creaking_heart", "state": {"creaking_heart_state": "awake"}}
            ]}"#,
            r#"{"minecraft:can_break": {"predicates": [
                {"blocks": "minecraft:creaking_heart", "state": {"active": "true"}}
            ]}}"#,
        ),
        same(
            r#"{"minecraft:trim": {
                "material": {
                    "asset_name": "gold", "description": "m",
                    "override_armor_assets": {"minecraft:gold": "gold_darker"}
                },
                "pattern": {"asset_id": "minecraft:wild", "description": "p", "decal": false}
            }}"#,
            r#"{"minecraft:trim": {
                "material": {
                    "asset_name": "gold", "description": "m",
                    "ingredient": "minecraft:gold_ingot",
                    "override_armor_assets": {"minecraft:gold": "gold_darker"}
                },
                "pattern": {
                    "asset_id": "minecraft:wild", "description": "p", "decal": false,
                    "template_item": "minecraft:wild_armor_trim_smithing_template"
                }
            }}"#,
        ),
    ];
    [components, text_rows(), held_rows()]
        .into_iter()
        .flatten()
        .collect()
}

#[test]
fn a_hover_item_gets_the_older_saved_form() {
    let mut rows = shared();
    let hiding = |hidden: &str| {
        r#"{"minecraft:tooltip_display": {"hidden_components": ["$"]}}"#.replace('$', hidden)
    };
    rows.extend([
        lossy(
            r#"{
                "minecraft:equippable": {"slot": "saddle"},
                "minecraft:break_sound": "minecraft:block.stone.break",
                "minecraft:damage": "x",
                "!minecraft:break_sound": {}
            }"#,
            "{}",
            4,
        ),
        lossy(
            r#"{"minecraft:can_break": {
                "blocks": "minecraft:stone", "components": {"minecraft:damage": 1}
            }}"#,
            r#"{"minecraft:can_break": {"predicates": [{"blocks": "minecraft:stone"}]}}"#,
            1,
        ),
        same(
            r#"{"minecraft:tool": {"rules": [], "can_destroy_blocks_in_creative": false}}"#,
            r#"{"minecraft:tool": {"rules": []}}"#,
        ),
        same(
            r#"{"minecraft:item_name": {
                "text": "n", "hover_event": {"action": "show_text", "value": "h"}
            }}"#,
            r#"{"minecraft:item_name": "{\"text\":\"n\"}"}"#,
        ),
        same(
            hiding("minecraft:map_id"),
            r#"{"minecraft:hide_additional_tooltip": {}}"#,
        ),
        lossy(hiding("minecraft:damage"), "{}", 1),
        same(
            r#"{"minecraft:can_break": {"blocks": "minecraft:stone", "nbt": "{a:1}"}}"#,
            r#"{"minecraft:can_break": {"predicates": [
                {"blocks": "minecraft:stone", "nbt": {"a": 1}}
            ]}}"#,
        ),
        Case {
            item: "minecraft:music_disc_cat",
            newer: hiding("minecraft:jukebox_playable"),
            older: r#"{"minecraft:jukebox_playable": {
                "song": "minecraft:cat", "show_in_tooltip": false
            }}"#
            .to_string(),
            lost: 0,
        },
    ]);
    for row in rows {
        let mut run = Run::new();
        assert_eq!(
            chat(&mut run, &newer_hover(row.item, &row.newer)),
            sorted(tag(&older_hover(row.item, &row.older)))
        );
        assert_eq!(run.session.counters.degraded, row.lost, "{}", row.newer);
    }
}

#[test]
fn a_hover_item_of_a_creative_stack_gets_the_newer_saved_form() {
    let mut rows = shared();
    rows.push(lossy(
        r#"{"minecraft:custom_name": "not json {"}"#,
        r#"{"minecraft:custom_name": "not json {"}"#,
        1,
    ));
    rows.push(lossy("{}", r#"{"minecraft:damage": "x", "a:b": 1}"#, 2));
    for row in rows {
        let mut run = Run::new();
        let text = encoded(tag(&older_hover(row.item, &row.older)));
        let value = creative_value(&mut run, "custom_name", text);
        assert_eq!(
            sorted(NbtTag::decode(&mut value.as_slice()).unwrap()),
            sorted(tag(&newer_hover(row.item, &row.newer)))
        );
        assert_eq!(run.session.counters.pruned, row.lost, "{}", row.older);
    }
}

struct Lock {
    newer: &'static str,
    older: &'static str,
    back: &'static str,
    degraded: u64,
}

const LOCKS: [Lock; 4] = [
    Lock {
        newer: r#"{"items": "minecraft:stick", "components": {"minecraft:dyed_color": 7},
            "predicates": {"minecraft:damage": {"durability": 3}}}"#,
        older: r#"{"items": "minecraft:stick",
            "components": {"minecraft:dyed_color": {"rgb": 7}},
            "predicates": {"minecraft:damage": {"durability": 3}}}"#,
        back: r#"{"items": "minecraft:stick", "components": {"minecraft:dyed_color": 7},
            "predicates": {"minecraft:damage": {"durability": 3}}}"#,
        degraded: 0,
    },
    Lock {
        newer: r#"{"predicates": {"minecraft:custom_data": "{x:\"a\",y:[1,\"b\"]}"}}"#,
        older: r#"{"predicates": {"minecraft:custom_data": {"x": "a", "y": [1, "b"]}}}"#,
        back: r#"{"predicates": {"minecraft:custom_data": {"x": "a", "y": [1, "b"]}}}"#,
        degraded: 0,
    },
    Lock {
        newer: r#"{"predicates": {"minecraft:written_book_content": {"pages": {"contains": [
            {"text": "p", "click_event": {"action": "suggest_command", "command": "a"}}
        ]}}}}"#,
        older: r#"{"predicates": {"minecraft:written_book_content": {"pages": {"contains": [
            {"text": "p", "clickEvent": {"action": "suggest_command", "value": "a"}}
        ]}}}}"#,
        back: r#"{"predicates": {"minecraft:written_book_content": {"pages": {"contains": [
            {"text": "p", "click_event": {"action": "suggest_command", "command": "a"}}
        ]}}}}"#,
        degraded: 0,
    },
    Lock {
        newer: r#"{"predicates": {"minecraft:attribute_modifiers": {"modifiers": {
            "count": [{"test": {"slot": "saddle"}, "count": 1}]
        }}}}"#,
        older: r#"{"predicates": {"minecraft:attribute_modifiers": {"modifiers": {
            "count": [{"test": {"slot": "body"}, "count": 1}]
        }}}}"#,
        back: r#"{"predicates": {"minecraft:attribute_modifiers": {"modifiers": {
            "count": [{"test": {"slot": "body"}, "count": 1}]
        }}}}"#,
        degraded: 1,
    },
];

#[test]
fn a_lock_takes_the_saved_form() {
    let values = |lock: &str| vec![("lock", encoded(sorted(tag(lock))))];
    for row in LOCKS {
        let mut run = Run::new();
        assert_eq!(
            run.send(
                false,
                SET_CURSOR_ITEM,
                &stack(NEWER, "stick", &values(row.newer), &[])
            ),
            stack(OLDER, "stick", &values(row.older), &[]),
            "{}",
            row.newer
        );
        assert_eq!(
            creative_value(&mut run, "lock", encoded(sorted(tag(row.older)))),
            encoded(sorted(tag(row.back))),
            "{}",
            row.older
        );
        let counters = &run.session.counters;
        assert_eq!(
            (counters.degraded, counters.pruned),
            (row.degraded, 0),
            "{}",
            row.newer
        );
    }
}
