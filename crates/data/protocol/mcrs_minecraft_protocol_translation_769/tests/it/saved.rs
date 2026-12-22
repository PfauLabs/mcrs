use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::nbt::nbt_tag::NbtTag;
use mcrs_minecraft_protocol_clientbound::packet_ids::v770::play_clientbound::SET_CURSOR_ITEM;
use serde_json::{Value, json};

use crate::run::{NEWER, OLDER, Run, chat, creative_value, encoded, sorted, stack, tag};

struct Case {
    item: &'static str,
    newer: Value,
    older: Value,
    lost: u64,
}

fn same(newer: Value, older: Value) -> Case {
    lossy(newer, older, 0)
}

fn lossy(newer: Value, older: Value, lost: u64) -> Case {
    Case {
        item: "minecraft:stick",
        newer,
        older,
        lost,
    }
}

fn newer_hover(item: &str, components: &Value) -> Value {
    json!({"text": "t", "hover_event": {
        "action": "show_item", "id": item, "count": 1, "components": components
    }})
}

fn older_hover(item: &str, components: &Value) -> Value {
    json!({"text": "t", "hoverEvent": {"action": "show_item", "contents": {
        "id": item, "count": 1, "components": components
    }}})
}

fn shared() -> Vec<Case> {
    let modifier = |slot: &str| {
        json!([{"type": "minecraft:armor", "id": "a:b", "amount": 1.5,
            "operation": "add_value", "slot": slot}])
    };
    let clicked = json!({"text": "n", "bold": true,
        "click_event": {"action": "suggest_command", "command": "a"}});
    let older_clicked = json!({"text": "n", "bold": true,
        "clickEvent": {"action": "suggest_command", "value": "a"}});
    vec![
        same(
            json!({"minecraft:unbreakable": {}, "!minecraft:lore": {}}),
            json!({"minecraft:unbreakable": {}, "!minecraft:lore": {}}),
        ),
        same(
            json!({"minecraft:enchantments": {"minecraft:sharpness": 3}}),
            json!({"minecraft:enchantments": {"levels": {"minecraft:sharpness": 3}}}),
        ),
        same(
            json!({
                "minecraft:dyed_color": 7,
                "minecraft:tooltip_display": {
                    "hide_tooltip": true,
                    "hidden_components": ["minecraft:dyed_color"]
                }
            }),
            json!({
                "minecraft:dyed_color": {"rgb": 7, "show_in_tooltip": false},
                "minecraft:hide_tooltip": {}
            }),
        ),
        same(
            json!({"minecraft:attribute_modifiers": modifier("body")}),
            json!({"minecraft:attribute_modifiers": {"modifiers": modifier("body")}}),
        ),
        same(
            json!({"minecraft:jukebox_playable": "minecraft:cat"}),
            json!({"minecraft:jukebox_playable": {"song": "minecraft:cat"}}),
        ),
        same(
            json!({"minecraft:can_break": [
                {"blocks": "minecraft:creaking_heart", "state": {"creaking_heart_state": "awake"}}
            ]}),
            json!({"minecraft:can_break": {"predicates": [
                {"blocks": "minecraft:creaking_heart", "state": {"active": "true"}}
            ]}}),
        ),
        same(
            json!({"minecraft:custom_name": clicked, "minecraft:lore": ["a", clicked]}),
            json!({
                "minecraft:custom_name": older_clicked.to_string(),
                "minecraft:lore": ["\"a\"", older_clicked.to_string()]
            }),
        ),
        same(
            json!({"minecraft:bundle_contents": [{
                "id": "minecraft:stick", "count": 1,
                "components": {"minecraft:dyed_color": 7}
            }]}),
            json!({"minecraft:bundle_contents": [{
                "id": "minecraft:stick", "count": 1,
                "components": {"minecraft:dyed_color": {"rgb": 7}}
            }]}),
        ),
        same(
            json!({"minecraft:container": [{"slot": 3, "item": {
                "id": "minecraft:stick", "count": 1,
                "components": {"minecraft:dyed_color": 7}
            }}]}),
            json!({"minecraft:container": [{"slot": 3, "item": {
                "id": "minecraft:stick", "count": 1,
                "components": {"minecraft:dyed_color": {"rgb": 7}}
            }}]}),
        ),
        same(
            json!({"minecraft:trim": {
                "material": {
                    "asset_name": "gold", "description": "m",
                    "override_armor_assets": {"minecraft:gold": "gold_darker"}
                },
                "pattern": {"asset_id": "minecraft:wild", "description": "p", "decal": false}
            }}),
            json!({"minecraft:trim": {
                "material": {
                    "asset_name": "gold", "description": "m",
                    "ingredient": "minecraft:gold_ingot",
                    "override_armor_assets": {"minecraft:gold": "gold_darker"}
                },
                "pattern": {
                    "asset_id": "minecraft:wild", "description": "p", "decal": false,
                    "template_item": "minecraft:wild_armor_trim_smithing_template"
                }
            }}),
        ),
    ]
}

#[test]
fn a_hover_item_gets_the_older_saved_form() {
    let mut rows = shared();
    let hiding =
        |hidden: &[&str]| json!({"minecraft:tooltip_display": {"hidden_components": hidden}});
    rows.extend([
        lossy(
            json!({
                "minecraft:equippable": {"slot": "saddle"},
                "minecraft:break_sound": "minecraft:block.stone.break",
                "minecraft:damage": "x",
                "!minecraft:break_sound": {}
            }),
            json!({}),
            3,
        ),
        lossy(
            json!({"minecraft:can_break": {
                "blocks": "minecraft:stone", "components": {"minecraft:damage": 1}
            }}),
            json!({"minecraft:can_break": {"predicates": [{"blocks": "minecraft:stone"}]}}),
            1,
        ),
        same(
            json!({"minecraft:tool": {"rules": [], "can_destroy_blocks_in_creative": false}}),
            json!({"minecraft:tool": {"rules": []}}),
        ),
        same(
            json!({"minecraft:item_name": {
                "text": "n", "hover_event": {"action": "show_text", "value": "h"}
            }}),
            json!({"minecraft:item_name": "{\"text\":\"n\"}"}),
        ),
        same(
            hiding(&["minecraft:map_id"]),
            json!({"minecraft:hide_additional_tooltip": {}}),
        ),
        lossy(hiding(&["minecraft:damage"]), json!({}), 1),
        Case {
            item: "minecraft:music_disc_cat",
            newer: hiding(&["minecraft:jukebox_playable"]),
            older: json!({"minecraft:jukebox_playable": {
                "song": "minecraft:cat", "show_in_tooltip": false
            }}),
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
    rows.push(same(
        json!({"minecraft:custom_name": "not json {"}),
        json!({"minecraft:custom_name": "not json {"}),
    ));
    rows.push(lossy(
        json!({}),
        json!({"minecraft:damage": "x", "a:b": 1}),
        2,
    ));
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

#[test]
fn a_lock_takes_the_saved_form() {
    let tests = json!({"minecraft:damage": {"durability": 3}});
    let newer = json!({
        "items": "minecraft:stick",
        "components": {"minecraft:dyed_color": 7},
        "predicates": tests
    });
    let older = json!({
        "items": "minecraft:stick",
        "components": {"minecraft:dyed_color": {"rgb": 7}},
        "predicates": tests
    });
    let mut run = Run::new();
    let values = |lock| vec![("lock", encoded(sorted(tag(lock))))];
    assert_eq!(
        run.send(
            false,
            SET_CURSOR_ITEM,
            &stack(NEWER, "stick", &values(&newer), &[])
        ),
        stack(OLDER, "stick", &values(&older), &[])
    );
    assert_eq!(
        creative_value(&mut run, "lock", encoded(sorted(tag(&older)))),
        encoded(sorted(tag(&newer)))
    );
    let counters = &run.session.counters;
    assert_eq!((counters.degraded, counters.pruned), (0, 0));
}
