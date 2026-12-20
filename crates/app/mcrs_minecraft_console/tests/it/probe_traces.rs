use crate::embedded_server::{EmbeddedHost, EmbeddedServer};
use mcrs_minecraft_engine_access::BanList;
use mcrs_minecraft_probe_trace::{KnownDifferences, Scenario, Trace, differences};
use std::fs;
use std::path::Path;
use std::time::Duration;

const PROBE: &str = concat!(env!("MCRS_WORKSPACE_ROOT"), "/tools/mcrs_minecraft_probe");

const QUIET: Duration = Duration::from_millis(250);

#[test]
fn the_scenarios_on_the_embedded_server_match_the_vanilla_traces() {
    let probe = Path::new(PROBE);
    for name in ["bans", "kick_parse", "chat_commands"] {
        let scenario: Scenario = serde_json::from_slice(
            &fs::read(probe.join(format!("scenarios/{name}.json"))).unwrap(),
        )
        .unwrap();
        let vanilla: Trace =
            serde_json::from_slice(&fs::read(probe.join(format!("traces/{name}.json"))).unwrap())
                .unwrap();
        let known: KnownDifferences = serde_json::from_slice(
            &fs::read(probe.join(format!("traces/{name}.mcrs.json"))).unwrap(),
        )
        .unwrap();
        let run = known.mcrs_scenario(&scenario).unwrap();

        let directory =
            std::env::temp_dir().join(format!("mcrs-probe-{name}-{}", std::process::id()));
        fs::create_dir_all(&directory).unwrap();
        let ban_file = directory.join("banned-players.json");
        fs::write(
            &ban_file,
            serde_json::to_vec(&scenario.target.banned_players).unwrap(),
        )
        .unwrap();

        let server = EmbeddedServer::start(&scenario.target, BanList::read(&ban_file));
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let mut host = EmbeddedHost {
            server: &server,
            ban_file: Some(ban_file.clone()),
        };
        let mcrs = runtime.block_on(mcrs_minecraft_probe::run(
            &run,
            server.address,
            QUIET,
            &mut host,
        ));
        server.stop();
        fs::remove_dir_all(&directory).ok();

        let differences = differences(&vanilla, &known, &mcrs.unwrap()).unwrap();
        assert!(
            differences.is_empty(),
            "{name}: the embedded server differs from the vanilla trace and the known differences:\n{differences}"
        );
    }
}
