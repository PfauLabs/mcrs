use crate::embedded_server::EmbeddedServer;
use mcrs_minecraft_engine_access::BanList;
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_probe_trace::{
    Host, KnownDifferences, PlayerBan, Scenario, StepTrace, Trace, TreeNode, TreeNodeKind,
};
use serde::Serialize;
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
        let expected = Compared::of(expected);
        let found = Compared::of(found);
        if expected != found {
            writeln!(
                text,
                "step {}\n  {origin}: {}\n  mcrs: {}",
                reference.id,
                serde_json::to_string(&expected)?,
                serde_json::to_string(&found)?
            )?;
        }
    }
    Ok(text)
}

#[derive(Debug, PartialEq, Serialize)]
struct Compared<'a> {
    #[serde(flatten)]
    step: StepTrace,
    #[serde(skip_serializing_if = "Option::is_none")]
    command_trees: Option<Vec<TreeShape<'a>>>,
}

#[derive(Debug, PartialEq, Serialize)]
struct TreeShape<'a> {
    client: &'a str,
    roots: Vec<NodeShape<'a>>,
}

#[derive(Debug, PartialEq, Serialize)]
struct NodeShape<'a> {
    #[serde(flatten)]
    kind: &'a TreeNodeKind,
    executable: bool,
    restricted: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    redirect: Option<Redirect<'a>>,
    children: Vec<NodeShape<'a>>,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(untagged)]
enum Redirect<'a> {
    Path(Vec<&'a str>),
    Index(i32),
}

impl<'a> Compared<'a> {
    fn of(step: &'a StepTrace) -> Self {
        let trees = step.command_trees.as_ref().map(|trees| {
            trees
                .iter()
                .map(|tree| {
                    let mut paths = Vec::new();
                    for root in &tree.roots {
                        node_paths(root, &mut Vec::new(), &mut paths);
                    }
                    TreeShape {
                        client: &tree.client,
                        roots: tree.roots.iter().map(|root| shape(root, &paths)).collect(),
                    }
                })
                .collect()
        });
        Self {
            step: StepTrace {
                command_trees: None,
                ..step.clone()
            },
            command_trees: trees,
        }
    }
}

fn node_name(node: &TreeNode) -> Option<&str> {
    match &node.kind {
        TreeNodeKind::Root => None,
        TreeNodeKind::Literal { name } | TreeNodeKind::Argument { name, .. } => Some(name),
    }
}

fn node_paths<'a>(
    node: &'a TreeNode,
    path: &mut Vec<&'a str>,
    paths: &mut Vec<(i32, Vec<&'a str>)>,
) {
    let Some(name) = node_name(node) else {
        return;
    };
    path.push(name);
    paths.push((node.index, path.clone()));
    for child in &node.children {
        node_paths(child, path, paths);
    }
    path.pop();
}

fn shape<'a>(node: &'a TreeNode, paths: &[(i32, Vec<&'a str>)]) -> NodeShape<'a> {
    NodeShape {
        kind: &node.kind,
        executable: node.executable,
        restricted: node.restricted,
        redirect: node.redirect.map(|redirect| {
            paths
                .iter()
                .find(|(index, _)| *index == redirect)
                .map_or(Redirect::Index(redirect), |(_, path)| {
                    Redirect::Path(path.clone())
                })
        }),
        children: node
            .children
            .iter()
            .map(|child| shape(child, paths))
            .collect(),
    }
}
