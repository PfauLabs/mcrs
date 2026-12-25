use std::net::IpAddr;
use std::path::PathBuf;
use std::str::FromStr;

use anyhow::{Context, bail};

use crate::compare::compare;
use crate::driver::{Remote, RunPlan, run_all};
use crate::launch::{Launch, Profiler};
use mcrs_minecraft_lobby_scenario::{
    Burst, ClientShare, PRESETS, Scenario, mixed_clients, read_flows,
};
use mcrs_minecraft_lobby_server::{ServerArgs, serve};

const LOOPBACK: &str = "127.0.0.1:0";
const USAGE: &str =
    "usage: lobby-bench run|setup|server|compare|presets; see benchmarks/lobby-bench/README.md";

struct Words<'a>(std::slice::Iter<'a, String>);

impl Words<'_> {
    fn next(&mut self) -> Option<&str> {
        self.0.next().map(String::as_str)
    }

    fn value<T: FromStr>(&mut self, option: &str) -> anyhow::Result<T>
    where
        T::Err: std::error::Error + Send + Sync + 'static,
    {
        let text = self
            .next()
            .with_context(|| format!("{option} needs a value"))?;
        text.parse()
            .with_context(|| format!("{option} does not take {text}"))
    }
}

pub fn run(words: &[String]) -> anyhow::Result<()> {
    if words.iter().any(|word| word == "--help" || word == "-h") {
        println!("{USAGE}");
        return Ok(());
    }
    let mut words = Words(words.iter());
    match words.next() {
        Some("run") => run_all(&run_plan(words)?),
        Some("setup") => {
            let server = run_plan(words)?.scenario.server;
            println!("{}", serde_json::to_string(&server)?);
            Ok(())
        }
        Some("server") => serve(&server_args(words)?),
        Some("compare") => {
            let before: PathBuf = words.value("compare")?;
            let after: PathBuf = words.value("compare")?;
            let mut fail_on = Vec::new();
            while let Some(option) = words.next() {
                match option {
                    "--fail-on" => fail_on.push(words.value("--fail-on")?),
                    other => bail!("no option {other}"),
                }
            }
            compare(&before, &after, &fail_on)
        }
        Some("presets") => {
            for (name, what) in PRESETS {
                println!("{name:<14}{what}");
            }
            Ok(())
        }
        _ => bail!(USAGE),
    }
}

fn server_args(mut words: Words<'_>) -> anyhow::Result<ServerArgs> {
    let mut args = ServerArgs {
        setup: Scenario::default().server,
        bind: LOOPBACK.parse()?,
        control: LOOPBACK.parse()?,
        proxies: Vec::new(),
    };
    while let Some(option) = words.next() {
        match option {
            "--setup" => {
                let file: PathBuf = words.value("--setup")?;
                args.setup = serde_json::from_str(&std::fs::read_to_string(file)?)?;
            }
            "--bind" => args.bind = words.value("--bind")?,
            "--control" => args.control = words.value("--control")?,
            "--proxy" => args.proxies.push(words.value::<IpAddr>("--proxy")?),
            other => bail!("no option {other} of the server"),
        }
    }
    Ok(args)
}

fn run_plan(mut words: Words<'_>) -> anyhow::Result<RunPlan> {
    let mut plan = RunPlan {
        scenario: Scenario::default(),
        launch: Launch {
            server: std::env::current_exe()?,
            bind: LOOPBACK.parse()?,
            proxies: Vec::new(),
            profiler: Profiler::None,
        },
        remote: None,
        repeat: 1,
        out: None,
    };
    while let Some(option) = words.next() {
        let option = option.to_owned();
        if !scenario_option(&option, &mut words, &mut plan.scenario)? {
            plan_option(&option, &mut words, &mut plan)?;
        }
    }
    plan.scenario.check()?;
    Ok(plan)
}

fn plan_option(option: &str, words: &mut Words<'_>, plan: &mut RunPlan) -> anyhow::Result<()> {
    match option {
        "--repeat" => plan.repeat = words.value(option)?,
        "--out" => plan.out = Some(words.value(option)?),
        "--profiler" => plan.launch.profiler = Profiler::parse(&words.value::<String>(option)?)?,
        "--server" => plan.launch.server = words.value(option)?,
        "--bind" => plan.launch.bind = words.value(option)?,
        "--proxy" => plan.launch.proxies.push(words.value(option)?),
        "--remote" => {
            plan.remote = Some(Remote {
                game: words.value(option)?,
                control: words.value(option)?,
            });
        }
        other => bail!("no option {other}; see benchmarks/lobby-bench/README.md"),
    }
    Ok(())
}

fn scenario_option(
    option: &str,
    words: &mut Words<'_>,
    scenario: &mut Scenario,
) -> anyhow::Result<bool> {
    match option {
        "--preset" => *scenario = Scenario::preset(&words.value::<String>(option)?)?,
        "--scenario" => {
            let file: PathBuf = words.value(option)?;
            *scenario = serde_json::from_str(&std::fs::read_to_string(file)?)?;
        }
        "--timeline" => {
            let file: PathBuf = words.value(option)?;
            scenario.burst = Burst::Recorded(read_flows(&std::fs::read_to_string(file)?)?);
        }
        "--seed" => scenario.seed = words.value(option)?,
        "--players" => {
            let joins = words.value(option)?;
            match &mut scenario.burst {
                Burst::Shaped { players, .. } | Burst::Batches { players, .. } => *players = joins,
                Burst::Recorded(_) => bail!("--players does not change a recorded burst"),
            }
        }
        "--steady" => scenario.seconds.steady = words.value(option)?,
        "--clients" => {
            scenario.clients = match words.value::<String>(option)?.as_str() {
                "mixed" => mixed_clients(),
                "native" => Scenario::default().clients,
                other => vec![ClientShare {
                    protocol: other
                        .parse()
                        .context("--clients is mixed, native or a protocol")?,
                    weight: 1.0,
                }],
            }
        }
        "--view" => scenario.crowd.view_distance = words.value(option)?,
        "--moving" => scenario.crowd.moving_share = words.value(option)?,
        "--still" => {
            scenario.crowd.moving_share = 0.0;
            scenario.crowd.looks_per_second = 0.0;
            scenario.crowd.jumps_per_minute = 0.0;
            scenario.crowd.swings_per_minute = 0.0;
        }
        "--visible" => scenario.server.visible_players = Some(words.value(option)?),
        "--visible-turn" => scenario.server.visible_turn_seconds = Some(words.value(option)?),
        "--shown-limit" => scenario.server.shown_limit = Some(words.value(option)?),
        "--listed" => scenario.server.listed_players = Some(words.value(option)?),
        "--full-views" => {
            scenario.server.full_views_per_second = Some(words.value(option)?);
        }
        "--compression" => scenario.server.compression_threshold = words.value(option)?,
        "--no-join-messages" => scenario.server.join_messages = false,
        "--log" => scenario.server.log = words.value(option)?,
        "--mbit" => scenario.link.total_mbit = Some(words.value(option)?),
        "--client-mbit" => scenario.link.client_mbit = Some(words.value(option)?),
        "--round-trip" => scenario.link.round_trip_ms = words.value(option)?,
        "--jitter" => scenario.link.jitter_ms = words.value(option)?,
        _ => return Ok(false),
    }
    Ok(true)
}
