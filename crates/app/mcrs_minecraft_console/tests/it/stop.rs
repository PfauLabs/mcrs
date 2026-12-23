use crate::embedded_server::EmbeddedServer;
use mcrs_minecraft_engine_access::BanList;
use mcrs_minecraft_probe_trace::{Observed, Scenario};

const STOP_FROM_THE_OWNER: &str = r#"{
    "target": { "operators": ["stopowner"], "operator_levels": { "stopowner": 4 } },
    "observe": { "chat": true },
    "steps": [
        { "id": "join-stopowner", "join": "stopowner" },
        { "id": "join-stopplain", "join": "stopplain" },
        { "id": "stop", "command": { "client": "stopowner", "line": "stop" } }
    ]
}"#;

const STOPPED_BY_THE_OWNER: &str = r#"{ "command": {
    "replies": [{ "translate": "commands.stop.stopping" }],
    "disconnects": [
        { "client": "stopowner", "reason": { "translate": "multiplayer.disconnect.server_shutdown" } },
        { "client": "stopplain", "reason": { "translate": "multiplayer.disconnect.server_shutdown" } }
    ]
} }"#;

const STOP_FROM_THE_CONSOLE: &str = r#"{
    "target": { "operators": ["stopowner"], "operator_levels": { "stopowner": 4 } },
    "observe": { "chat": true },
    "steps": [
        { "id": "join-stopowner", "join": "stopowner" },
        { "id": "join-stopplain", "join": "stopplain" },
        { "id": "stop", "console": { "lines": ["stop"] } }
    ]
}"#;

const STOPPED_BY_THE_CONSOLE: &str = r#"{ "console": {
    "output": ["Stopping the server"],
    "chat": [{ "client": "stopowner", "text": {
        "translate": "chat.type.admin",
        "with": ["Server", { "translate": "commands.stop.stopping" }],
        "color": "gray",
        "italic": true
    } }]
} }"#;

fn stops_the_server(server: EmbeddedServer, scenario: &Scenario) -> Observed {
    let trace = server.run(scenario, None).unwrap();
    server.wait_for_exit();
    trace.steps.into_iter().next_back().unwrap().observed
}

#[test]
fn stop_from_the_owner_replies_and_disconnects_every_player() {
    let scenario: Scenario = serde_json::from_str(STOP_FROM_THE_OWNER).unwrap();
    let expected: Observed = serde_json::from_str(STOPPED_BY_THE_OWNER).unwrap();
    let server = EmbeddedServer::start(&scenario.target, BanList::default());

    assert_eq!(stops_the_server(server, &scenario), expected);
}

#[test]
fn console_lines_answer_in_english_and_stop_shuts_the_server_down() {
    let scenario: Scenario = serde_json::from_str(STOP_FROM_THE_CONSOLE).unwrap();
    let expected: Observed = serde_json::from_str(STOPPED_BY_THE_CONSOLE).unwrap();
    let server = EmbeddedServer::start(&scenario.target, BanList::default());

    let feedback = server
        .console(&["kill @e[type=!player]".to_owned()])
        .unwrap();
    let handed_off = server
        .console_until(
            &["execute in minecraft:the_nether run kill @e[type=!player]".to_owned()],
            "execute in minecraft:the_nether run say console-end",
        )
        .unwrap();
    let parse_error = server.console(&["kill @e[limit=0]".to_owned()]).unwrap();
    let stopped = stops_the_server(server, &scenario);

    assert_eq!(feedback, ["No entity was found"]);
    assert_eq!(handed_off, ["No entity was found"]);
    assert_eq!(parse_error.len(), 2, "{parse_error:?}");
    assert_eq!(parse_error[0], "Limit must be at least 1");
    assert!(
        parse_error[1].ends_with("@e[limit=0]<--[HERE]"),
        "{parse_error:?}"
    );
    assert_eq!(stopped, expected, "stop from the console");
}
