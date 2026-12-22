use crate::embedded_server::EmbeddedServer;
use mcrs_minecraft_engine_access::BanList;
use mcrs_minecraft_probe_trace::{KnownDifferences, Scenario, Trace, differences};
use std::fs;
use std::path::Path;

const PROBE: &str = "../../../tools/mcrs_minecraft_probe";

#[test]
fn the_scenarios_on_the_embedded_server_match_the_vanilla_traces() {
    std::thread::scope(|scope| {
        for name in ["bans", "kick_parse", "chat_commands"] {
            scope.spawn(move || matches_the_vanilla_trace(name));
        }
    });
}

fn matches_the_vanilla_trace(name: &str) {
    let probe = Path::new(PROBE);
    let scenario: Scenario =
        serde_json::from_slice(&fs::read(probe.join(format!("scenarios/{name}.json"))).unwrap())
            .unwrap();
    let vanilla: Trace =
        serde_json::from_slice(&fs::read(probe.join(format!("traces/{name}.json"))).unwrap())
            .unwrap();
    let known: KnownDifferences =
        serde_json::from_slice(&fs::read(probe.join(format!("traces/{name}.mcrs.json"))).unwrap())
            .unwrap();
    let run = known.mcrs_scenario(&scenario);

    let directory = std::env::temp_dir().join(format!("mcrs-probe-{name}-{}", std::process::id()));
    fs::create_dir_all(&directory).unwrap();
    let ban_file = directory.join("banned-players.json");
    fs::write(
        &ban_file,
        serde_json::to_vec(&scenario.target.banned_players).unwrap(),
    )
    .unwrap();

    let server = EmbeddedServer::start(&scenario.target, BanList::read(&ban_file));
    let mcrs = server.run(&run, Some(ban_file));
    server.stop();
    fs::remove_dir_all(&directory).ok();

    let differences = differences(&vanilla, &known, &mcrs.unwrap()).unwrap();
    assert!(
        differences.is_empty(),
        "{name}: the embedded server differs from the vanilla trace and the known differences:\n{differences}"
    );
}
