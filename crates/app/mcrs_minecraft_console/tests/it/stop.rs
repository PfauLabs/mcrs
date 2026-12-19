use crate::embedded_server::EmbeddedServer;
use mcrs_minecraft_engine_access::BanList;
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_probe_trace::{Host, Observed, PlayerBan, Scenario};
use std::time::Duration;

const QUIET: Duration = Duration::from_millis(250);

struct ConsoleHost<'a>(&'a EmbeddedServer);

impl Host for ConsoleHost<'_> {
    fn read_player_bans(&mut self) -> anyhow::Result<Vec<PlayerBan>> {
        anyhow::bail!("the stop test reads no bans")
    }

    fn read_player_file(&mut self, _player: &str) -> anyhow::Result<NbtCompound> {
        anyhow::bail!("the stop test reads no player files")
    }

    fn console(&mut self, lines: &[String]) -> anyhow::Result<Vec<String>> {
        self.0.console(lines)
    }

    fn restart_server(&mut self) -> anyhow::Result<()> {
        anyhow::bail!("the stop test does not restart the server")
    }
}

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
        let server = EmbeddedServer::start(&scenario.target.operators, BanList::default());
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let trace = runtime
            .block_on(mcrs_minecraft_probe::run(
                &scenario,
                server.address,
                QUIET,
                &mut ConsoleHost(&server),
            ))
            .unwrap();
        server.wait_for_exit();

        let stop = trace.steps.last().unwrap();
        assert_eq!(stop.observed, expected, "stop from the {source}");
    }
}
