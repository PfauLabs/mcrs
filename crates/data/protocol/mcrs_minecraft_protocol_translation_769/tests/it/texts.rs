use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::nbt::nbt_tag::NbtTag;
use mcrs_minecraft_protocol_clientbound::packet_ids::v770::login_clientbound::LOGIN_DISCONNECT;
use mcrs_minecraft_protocol_translation_core::Phase;
use serde_json::{Value, json};

use crate::run::{Run, chat, creative_value, encoded, sorted, tag, var};

const UUID: &str = "00000000-0000-0001-0000-000000000002";

struct Case {
    newer: Value,
    older: Value,
    lost: u64,
}

fn case(newer: Value, older: Value) -> Case {
    Case {
        newer,
        older,
        lost: 0,
    }
}

fn click(newer: Value, older: Value) -> Case {
    case(
        json!({"text": "t", "click_event": newer}),
        json!({"text": "t", "clickEvent": older}),
    )
}

fn shared() -> Vec<Case> {
    let newer = json!({"text": "n", "click_event": {"action": "change_page", "page": 2}});
    let older = json!({"text": "n", "clickEvent": {"action": "change_page", "value": "2"}});
    vec![
        click(
            json!({"action": "open_url", "url": "https://a.b"}),
            json!({"action": "open_url", "value": "https://a.b"}),
        ),
        click(
            json!({"action": "run_command", "command": "/say a"}),
            json!({"action": "run_command", "value": "/say a"}),
        ),
        click(
            json!({"action": "suggest_command", "command": "say"}),
            json!({"action": "suggest_command", "value": "say"}),
        ),
        click(
            json!({"action": "copy_to_clipboard", "value": "c"}),
            json!({"action": "copy_to_clipboard", "value": "c"}),
        ),
        case(
            json!({"text": "t", "extra": [newer], "bold": true}),
            json!({"text": "t", "extra": [older], "bold": true}),
        ),
        case(
            json!({"translate": "k", "with": [newer]}),
            json!({"translate": "k", "with": [older]}),
        ),
        case(
            json!({"text": "t", "hover_event": {"action": "show_text", "value": newer}}),
            json!({"text": "t", "hoverEvent": {"action": "show_text", "contents": older}}),
        ),
        case(
            json!({"text": "t", "hover_event": {
                "action": "show_entity", "id": "minecraft:cow", "uuid": UUID, "name": newer
            }}),
            json!({"text": "t", "hoverEvent": {"action": "show_entity", "contents": {
                "type": "minecraft:cow", "id": UUID, "name": older
            }}}),
        ),
        case(
            json!({"text": "t", "hover_event": {
                "action": "show_item", "id": "minecraft:stick", "count": 3
            }}),
            json!({"text": "t", "hoverEvent": {"action": "show_item", "contents": {
                "id": "minecraft:stick", "count": 3
            }}}),
        ),
    ]
}

#[test]
fn a_text_gets_the_older_events() {
    let mut rows = shared();
    rows.extend([
        click(
            json!({"action": "run_command", "command": "say a"}),
            json!({"action": "run_command", "value": "/say a"}),
        ),
        case(
            json!({"text": "t", "hover_event": {
                "action": "show_entity", "id": "minecraft:splash_potion", "uuid": UUID
            }}),
            json!({"text": "t", "hoverEvent": {"action": "show_entity", "contents": {
                "type": "minecraft:potion", "id": UUID
            }}}),
        ),
        Case {
            newer: json!({"text": "t", "click_event": {"action": "custom", "id": "a:b"}}),
            older: json!({"text": "t"}),
            lost: 1,
        },
    ]);
    for row in rows {
        let mut run = Run::new();
        assert_eq!(chat(&mut run, &row.newer), sorted(tag(&row.older)));
        assert_eq!(run.session.counters.degraded, row.lost, "{}", row.newer);
    }
}

#[test]
fn a_text_of_a_creative_stack_gets_the_newer_events() {
    let mut rows = shared();
    let page = |page: i32| json!({"action": "change_page", "page": page});
    let older_page = |page: &str| json!({"action": "change_page", "value": page});
    rows.extend([
        click(page(1), older_page("0")),
        click(page(1), older_page("x")),
        case(
            json!({"text": "t", "hover_event": {
                "action": "show_entity", "id": "minecraft:splash_potion", "uuid": UUID
            }}),
            json!({"text": "t", "hoverEvent": {"action": "show_entity", "contents": {
                "type": "minecraft:potion", "id": UUID
            }}}),
        ),
        Case {
            newer: json!({"text": "t"}),
            older: json!({"text": "t", "clickEvent": {"action": "open_url", "value": "file:/a"}}),
            lost: 1,
        },
        Case {
            newer: json!({"text": "t"}),
            older: json!({"text": "t", "clickEvent": {"action": "open_file", "value": "/a"}}),
            lost: 1,
        },
    ]);
    for row in rows {
        let text = encoded(tag(&row.older));
        for (component, head) in [("custom_name", Vec::new()), ("lore", var(1))] {
            let mut run = Run::new();
            let value = creative_value(&mut run, component, [head.clone(), text.clone()].concat());
            let mut rest = value.strip_prefix(head.as_slice()).unwrap();
            let sent = NbtTag::decode(&mut rest).unwrap();
            assert!(rest.is_empty());
            assert_eq!(sorted(sent), sorted(tag(&row.newer)), "{component}");
            assert_eq!(run.session.counters.pruned, row.lost, "{}", row.older);
        }
    }
}

#[test]
fn a_login_disconnect_keeps_its_json_and_its_hovers() {
    for row in shared() {
        let mut run = Run::new();
        let body = encoded(row.newer.to_string().as_str());
        let sent = run.send_in(Phase::Login, false, LOGIN_DISCONNECT, &body);
        let json = <&str>::decode(&mut sent.as_slice()).unwrap();
        assert_eq!(serde_json::from_str::<Value>(json).unwrap(), row.older);
        assert_eq!(run.session.counters.degraded, 0, "{}", row.newer);
    }
}
