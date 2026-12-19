use crate::embedded_server::EmbeddedServer;
use mcrs_minecraft_engine_access::BanList;
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_probe_trace::{Host, KnownDifferences, PlayerBan, Scenario, Trace, differences};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const PROBE: &str = concat!(env!("MCRS_WORKSPACE_ROOT"), "/tools/mcrs_minecraft_probe");

const QUIET: Duration = Duration::from_millis(250);

struct EmbeddedHost<'a> {
    server: &'a EmbeddedServer,
    ban_file: PathBuf,
}

impl Host for EmbeddedHost<'_> {
    fn read_player_bans(&mut self) -> anyhow::Result<Vec<PlayerBan>> {
        Ok(serde_json::from_slice(&fs::read(&self.ban_file)?)?)
    }

    fn read_player_file(&mut self, _player: &str) -> anyhow::Result<NbtCompound> {
        anyhow::bail!("the embedded server host does not read player files")
    }

    fn console(&mut self, lines: &[String]) -> anyhow::Result<Vec<String>> {
        self.server.console(lines)
    }

    fn restart_server(&mut self) -> anyhow::Result<()> {
        anyhow::bail!("the embedded server host does not restart the server")
    }

    fn await_command_completion(
        &mut self,
        player: &str,
        since: Instant,
        deadline: Instant,
    ) -> anyhow::Result<bool> {
        Ok(self
            .server
            .await_command_completion(player, since, deadline))
    }
}

#[test]
fn the_clear_scenario_on_the_embedded_server_matches_the_vanilla_trace() {
    matches_the_vanilla_trace("clear");
}

mod exhaustive {
    #[test]
    fn the_scenarios_on_the_embedded_server_match_the_vanilla_traces() {
        for name in [
            "bans",
            "kick_parse",
            "chat_commands",
            "give_checks",
            "give_item_form",
            "clear",
        ] {
            super::matches_the_vanilla_trace(name);
        }
    }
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
    let run = known.mcrs_scenario(&scenario).unwrap();

    let directory = std::env::temp_dir().join(format!("mcrs-probe-{name}-{}", std::process::id()));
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
        ban_file: ban_file.clone(),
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
