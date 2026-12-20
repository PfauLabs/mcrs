use crate::embedded_server::{EmbeddedHost, EmbeddedServer};
use mcrs_minecraft_engine_access::BanList;
use mcrs_minecraft_probe_trace::{Observed, Scenario};
use std::time::Duration;

const QUIET: Duration = Duration::from_millis(250);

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

#[test]
fn stop_gives_its_feedback_and_then_shuts_the_server_down() {
    for (source, scenario, expected) in [
        ("owner", STOP_FROM_THE_OWNER, STOPPED_BY_THE_OWNER),
        ("console", STOP_FROM_THE_CONSOLE, STOPPED_BY_THE_CONSOLE),
    ] {
        let scenario: Scenario = serde_json::from_str(scenario).unwrap();
        let expected: Observed = serde_json::from_str(expected).unwrap();
        let server = EmbeddedServer::start(&scenario.target, BanList::default());
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let trace = runtime
            .block_on(mcrs_minecraft_probe::run(
                &scenario,
                server.address,
                QUIET,
                &mut EmbeddedHost {
                    server: &server,
                    ban_file: None,
                },
            ))
            .unwrap();
        server.wait_for_exit();

        let stop = trace.steps.last().unwrap();
        assert_eq!(stop.observed, expected, "stop from the {source}");
    }
}
