use crate::embedded_server::EmbeddedServer;
use mcrs_minecraft_engine_access::BanList;
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_probe_trace::{Host, KnownDifferences, PlayerBan, Scenario, Trace};
use serde_json::Value;
use std::fmt::Write;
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
        let run = mcrs_scenario(&known, &scenario).unwrap();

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

        let differences = differences(&scenario, &vanilla, &known, &mcrs.unwrap()).unwrap();
        assert!(
            differences.is_empty(),
            "{name}: the embedded server differs from the vanilla trace and the known differences:\n{differences}"
        );
    }
}

fn skips(known: &KnownDifferences, id: &str) -> bool {
    known.skipped.iter().any(|skipped| skipped.id == id)
}

fn ids(known: &KnownDifferences) -> impl Iterator<Item = &str> {
    known
        .differences
        .iter()
        .map(|difference| difference.step.id.as_str())
        .chain(known.skipped.iter().map(|skipped| skipped.id.as_str()))
}

fn mcrs_scenario(known: &KnownDifferences, scenario: &Scenario) -> anyhow::Result<Scenario> {
    let mut mcrs = scenario.clone();
    mcrs.steps.retain(|step| !skips(known, &step.id));
    for step in &mut mcrs.steps {
        let replaced = known
            .differences
            .iter()
            .find(|difference| difference.step.id == step.id)
            .and_then(|difference| difference.action.clone());
        if let Some(action) = replaced {
            step.action = action;
        }
    }
    Ok(serde_json::from_value(serde_json::to_value(&mcrs)?)?)
}

fn differences(
    scenario: &Scenario,
    vanilla: &Trace,
    known: &KnownDifferences,
    mcrs: &Trace,
) -> anyhow::Result<String> {
    let mut text = String::new();
    for (index, id) in ids(known).enumerate() {
        if ids(known).take(index).any(|earlier| earlier == id) {
            writeln!(text, "the step {id} has two known differences")?;
        }
        if !scenario.steps.iter().any(|step| step.id == id) {
            writeln!(
                text,
                "the known difference {id} names no step of the scenario"
            )?;
        }
    }
    if vanilla.version != mcrs.version {
        writeln!(
            text,
            "version\n  vanilla: {:?}\n  mcrs: {:?}",
            vanilla.version, mcrs.version
        )?;
    }
    let compared = vanilla.steps.iter().filter(|step| !skips(known, &step.id));
    if compared.clone().count() != mcrs.steps.len() {
        writeln!(
            text,
            "step count\n  vanilla: {}\n  mcrs: {}",
            compared.clone().count(),
            mcrs.steps.len()
        )?;
    }
    for (reference, found) in compared.zip(&mcrs.steps) {
        let listed = known
            .differences
            .iter()
            .find(|difference| difference.step.id == reference.id);
        let (origin, expected) = match listed {
            Some(difference) => ("known difference", &difference.step),
            None => ("vanilla", reference),
        };
        let mut expected_json = serde_json::to_value(expected)?;
        let mut found_json = serde_json::to_value(found)?;
        drop_tree_numbering(&mut expected_json);
        drop_tree_numbering(&mut found_json);
        if expected_json != found_json {
            writeln!(
                text,
                "step {}\n  {origin}: {expected_json}\n  mcrs: {found_json}",
                reference.id
            )?;
        }
    }
    Ok(text)
}

fn drop_tree_numbering(step: &mut Value) {
    let Some(Value::Array(trees)) = step.get_mut("command_trees") else {
        return;
    };
    for tree in trees {
        if let Value::Object(tree) = tree {
            tree.remove("node_count");
            if let Some(Value::Array(roots)) = tree.get_mut("roots") {
                let mut paths = Vec::new();
                for root in roots.iter() {
                    node_paths(root, &mut Vec::new(), &mut paths);
                }
                roots
                    .iter_mut()
                    .for_each(|root| drop_node_index(root, &paths));
            }
        }
    }
}

fn node_paths(node: &Value, path: &mut Vec<Value>, paths: &mut Vec<(Value, Value)>) {
    let (Some(index), Some(name)) = (node.get("index"), node.get("name")) else {
        return;
    };
    path.push(name.clone());
    paths.push((index.clone(), Value::Array(path.clone())));
    if let Some(Value::Array(children)) = node.get("children") {
        for child in children {
            node_paths(child, path, paths);
        }
    }
    path.pop();
}

fn drop_node_index(node: &mut Value, paths: &[(Value, Value)]) {
    if let Value::Object(node) = node {
        node.remove("index");
        if let Some(redirect) = node.get_mut("redirect")
            && let Some((_, path)) = paths.iter().find(|(index, _)| index == redirect)
        {
            *redirect = path.clone();
        }
        if let Some(Value::Array(children)) = node.get_mut("children") {
            children
                .iter_mut()
                .for_each(|child| drop_node_index(child, paths));
        }
    }
}
