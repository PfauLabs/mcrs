mod capture;
mod dot;
mod model;
mod page;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use bevy_app::App;
use mcrs_minecraft_dimension_key::dimension_keys::OVERWORLD;
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;
use mcrs_minecraft_engine_server::runner::between_ticks;
use mcrs_minecraft_server::MinecraftServerPlugins;

use crate::capture::{CaptureSchedules, CapturedSchedule};
use crate::model::{ScheduleModel, phase_sets};

const OPENING_TIMEOUT: Duration = Duration::from_secs(60);

struct Args {
    schedule: Option<String>,
    phase: Option<String>,
    crate_filter: Option<String>,
    out: Option<PathBuf>,
}

fn args() -> Result<Args> {
    let mut args = Args {
        schedule: None,
        phase: None,
        crate_filter: None,
        out: None,
    };
    let mut given = std::env::args().skip(1);
    while let Some(flag) = given.next() {
        let value = given
            .next()
            .with_context(|| format!("{flag} needs a value"))?;
        match flag.as_str() {
            "--schedule" => args.schedule = Some(value),
            "--phase" => args.phase = Some(value),
            "--crate" => args.crate_filter = Some(value),
            "--out" => args.out = Some(value.into()),
            _ => bail!("unknown option {flag}; see tools/schedule-graph/README.md"),
        }
    }
    Ok(args)
}

fn render_svg(dot: &Path) -> Result<Option<String>> {
    let svg = dot.with_extension("svg");
    let status = Command::new("dot")
        .arg("-Tsvg")
        .arg("-o")
        .arg(&svg)
        .arg(dot)
        .status();
    let status = match status {
        Ok(status) => status,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error).context("dot did not start"),
    };
    if !status.success() {
        bail!("dot failed on {}: {status}", dot.display());
    }
    Ok(Some(std::fs::read_to_string(svg)?))
}

fn dimension_schedules(assets: &Path) -> Result<Vec<(String, CapturedSchedule)>> {
    let mut plugins = MinecraftServerPlugins::embedded();
    plugins.core.asset_path = Some(assets.display().to_string());
    plugins.network.announce_on_lan = false;
    "minecraft:debug_all_block_states".clone_into(&mut plugins.worlds.preset);
    let (sender, captured) = channel();
    let mut app = App::new();
    app.add_plugins(plugins).add_dimension_plugin_to(
        OVERWORLD,
        CaptureSchedules {
            groups: phase_sets().to_vec(),
            sender,
        },
    );
    app.finish();
    app.cleanup();
    let deadline = Instant::now() + OPENING_TIMEOUT;
    while Instant::now() < deadline {
        app.update();
        between_ticks(&mut app);
        if let Ok(schedules) = captured.try_recv() {
            return schedules;
        }
    }
    bail!(
        "the overworld did not open in {} s",
        OPENING_TIMEOUT.as_secs()
    )
}

fn main() -> Result<()> {
    let args = args()?;
    let root = mcrs_minecraft_fixtures::workspace_root().context("no workspace root")?;
    let out = args
        .out
        .clone()
        .unwrap_or_else(|| root.join("target/schedule-graph"));
    std::fs::create_dir_all(&out)?;

    let mut captured = dimension_schedules(&root.join("assets"))?;
    captured.retain(|(name, _)| args.schedule.as_ref().is_none_or(|wanted| name == wanted));
    captured.sort_by(|(a, _), (b, _)| (a != "FixedUpdate", a).cmp(&(b != "FixedUpdate", b)));
    if captured.is_empty() {
        bail!("the dimension has no such schedule");
    }

    let mut schedules = Vec::new();
    let mut graphviz = true;
    for (name, captured) in captured {
        if captured.systems.is_empty() {
            continue;
        }
        let model = ScheduleModel::new(name.clone(), captured);
        let folder = out.join(name.replace(|c: char| !c.is_ascii_alphanumeric(), "_"));
        std::fs::create_dir_all(&folder)?;
        let mut graphs = Vec::new();
        for graph in dot::graphs(
            &model,
            schedules.len(),
            args.phase.as_deref(),
            args.crate_filter.as_deref(),
        ) {
            let path = folder.join(format!("{}.dot", graph.name.replace(' ', "-")));
            std::fs::write(&path, &graph.dot)?;
            let svg = if graphviz { render_svg(&path)? } else { None };
            graphviz = svg.is_some();
            graphs.push((graph, svg));
        }
        model.print_summary();
        schedules.push((model, graphs));
    }

    if let Some(phase) = &args.phase
        && schedules.iter().all(|(_, graphs)| graphs.is_empty())
    {
        bail!("no schedule has systems in the phase {phase:?}");
    }

    if graphviz {
        let index = out.join("index.html");
        std::fs::write(&index, page::page(&schedules)?)?;
        println!("{}", index.display());
    } else {
        println!(
            "Graphviz is missing: `dot` is not on PATH, so only the DOT files are written to {}",
            out.display()
        );
    }
    Ok(())
}
