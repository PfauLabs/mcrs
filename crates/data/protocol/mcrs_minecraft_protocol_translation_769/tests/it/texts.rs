use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::nbt::nbt_tag::NbtTag;
use mcrs_minecraft_protocol_clientbound::packet_ids::v770::login_clientbound::LOGIN_DISCONNECT;
use mcrs_minecraft_protocol_translation_core::Phase;
use mcrs_minecraft_registry_fixtures::sorted;

use crate::run::{Run, chat, creative_value, encoded, tag, var};

struct Case {
    newer: String,
    older: String,
    lost: u64,
}

fn case(newer: impl Into<String>, older: impl Into<String>) -> Case {
    Case {
        newer: newer.into(),
        older: older.into(),
        lost: 0,
    }
}

fn click(newer: &str, older: &str) -> Case {
    case(
        r#"{"text": "t", "click_event": $}"#.replace('$', newer),
        r#"{"text": "t", "clickEvent": $}"#.replace('$', older),
    )
}

fn shared() -> Vec<Case> {
    let newer = r#"{"text": "n", "click_event": {"action": "change_page", "page": 2}}"#;
    let older = r#"{"text": "n", "clickEvent": {"action": "change_page", "value": "2"}}"#;
    vec![
        click(
            r#"{"action": "open_url", "url": "https://a.b"}"#,
            r#"{"action": "open_url", "value": "https://a.b"}"#,
        ),
        click(
            r#"{"action": "run_command", "command": "/say a"}"#,
            r#"{"action": "run_command", "value": "/say a"}"#,
        ),
        click(
            r#"{"action": "suggest_command", "command": "say"}"#,
            r#"{"action": "suggest_command", "value": "say"}"#,
        ),
        click(
            r#"{"action": "copy_to_clipboard", "value": "c"}"#,
            r#"{"action": "copy_to_clipboard", "value": "c"}"#,
        ),
        case(
            r#"{"text": "t", "extra": [$], "bold": true}"#.replace('$', newer),
            r#"{"text": "t", "extra": [$], "bold": true}"#.replace('$', older),
        ),
        case(
            r#"{"translate": "k", "with": [$]}"#.replace('$', newer),
            r#"{"translate": "k", "with": [$]}"#.replace('$', older),
        ),
        case(
            r#"{"text": "t", "hover_event": {"action": "show_text", "value": $}}"#
                .replace('$', newer),
            r#"{"text": "t", "hoverEvent": {"action": "show_text", "contents": $}}"#
                .replace('$', older),
        ),
        case(
            r#"{"text": "t", "hover_event": {
                "action": "show_entity", "id": "minecraft:cow",
                "uuid": "00000000-0000-0001-0000-000000000002",
                "name": $
            }}"#
            .replace('$', newer),
            r#"{"text": "t", "hoverEvent": {"action": "show_entity", "contents": {
                "type": "minecraft:cow",
                "id": "00000000-0000-0001-0000-000000000002",
                "name": $
            }}}"#
                .replace('$', older),
        ),
        case(
            r#"{"text": "t", "hover_event": {
                "action": "show_item", "id": "minecraft:stick", "count": 3
            }}"#,
            r#"{"text": "t", "hoverEvent": {"action": "show_item", "contents": {
                "id": "minecraft:stick", "count": 3
            }}}"#,
        ),
    ]
}

#[test]
fn a_text_gets_the_older_events() {
    let mut rows = shared();
    rows.extend([
        click(
            r#"{"action": "run_command", "command": "say a"}"#,
            r#"{"action": "run_command", "value": "/say a"}"#,
        ),
        case(
            r#"{"text": "t", "hover_event": {
                "action": "show_entity", "id": "minecraft:splash_potion",
                "uuid": "00000000-0000-0001-0000-000000000002"
            }}"#,
            r#"{"text": "t", "hoverEvent": {"action": "show_entity", "contents": {
                "type": "minecraft:potion",
                "id": "00000000-0000-0001-0000-000000000002"
            }}}"#,
        ),
        Case {
            newer: r#"{"text": "t", "click_event": {"action": "custom", "id": "a:b"}}"#.to_string(),
            older: r#"{"text": "t"}"#.to_string(),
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
    let page =
        |page: i32| r#"{"action": "change_page", "page": $}"#.replace('$', &page.to_string());
    let older_page = |page: &str| r#"{"action": "change_page", "value": "$"}"#.replace('$', page);
    let removed = |action: &str, value: &str| Case {
        newer: r#"{"text": "t"}"#.to_string(),
        older: format!(
            r#"{{"text": "t", "clickEvent": {{"action": "{action}", "value": "{value}"}}}}"#
        ),
        lost: 1,
    };
    rows.extend([
        click(
            r#"{"action": "open_url", "url": "HTTPS://a.b"}"#,
            r#"{"action": "open_url", "value": "HTTPS://a.b"}"#,
        ),
        removed("open_url", "http://a b"),
        removed("suggest_command", "a§b"),
        removed("open_url", "file:/a"),
        removed("open_file", "/a"),
        Case {
            newer: r#"{"text": "t"}"#.to_string(),
            older: r#"{"text": "t", "hoverEvent": {"action": "show_entity", "contents": {
                "type": "minecraft:cow"
            }}}"#
                .to_string(),
            lost: 1,
        },
        click(&page(1), &older_page("0")),
        click(&page(1), &older_page("x")),
        case(
            r#"{"text": "t", "hover_event": {
                "action": "show_entity", "id": "minecraft:splash_potion",
                "uuid": "00000000-0000-0001-0000-000000000002"
            }}"#,
            r#"{"text": "t", "hoverEvent": {"action": "show_entity", "contents": {
                "type": "potion",
                "id": "00000000-0000-0001-0000-000000000002"
            }}}"#,
        ),
        case(
            r#"{"text": "t", "hover_event": {
                "action": "show_entity", "id": "minecraft:splash_potion",
                "uuid": "00000000-0000-0001-0000-000000000002"
            }}"#,
            r#"{"text": "t", "hoverEvent": {"action": "show_entity", "contents": {
                "type": "minecraft:potion",
                "id": "00000000-0000-0001-0000-000000000002"
            }}}"#,
        ),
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
        let body = encoded(row.newer.as_str());
        let sent = run.send_in(Phase::Login, false, LOGIN_DISCONNECT, &body);
        let json = <&str>::decode(&mut sent.as_slice()).unwrap();
        assert_eq!(sorted(tag(json)), sorted(tag(&row.older)));
        assert_eq!(run.session.counters.degraded, 0, "{}", row.newer);
    }
}
