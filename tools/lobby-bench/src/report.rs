use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;

use mcrs_process_usage::OtherProcess;
use serde::{Deserialize, Serialize};

use crate::environment::Environment;
use crate::metrics::Metrics;
use mcrs_minecraft_lobby_scenario::Scenario;
use mcrs_minecraft_lobby_scenario::{
    ClientSample, JoinRecord, Loss, PacketCount, Phase, PhaseWindow, Probe, ServerSeries,
};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct PhasePackets {
    pub(crate) phase: Phase,
    pub(crate) packets: Vec<PacketCount>,
}

pub(crate) struct Series {
    pub(crate) phases: Vec<PhaseWindow>,
    pub(crate) server: ServerSeries,
    pub(crate) clients: Vec<ClientSample>,
    pub(crate) joins: Vec<JoinRecord>,
    pub(crate) losses: Vec<Loss>,
    pub(crate) probes: Vec<Probe>,
    pub(crate) packets: Vec<PhasePackets>,
    pub(crate) packet_kinds: Vec<String>,
    pub(crate) counts_allocations: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Load {
    pub(crate) busy_cores: f64,
    pub(crate) other_cores: f64,
    pub(crate) others: Vec<Other>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Other {
    pub(crate) name: String,
    pub(crate) cores: f64,
}

impl From<&OtherProcess> for Other {
    fn from(process: &OtherProcess) -> Self {
        Self {
            name: process
                .name
                .clone()
                .unwrap_or_else(|| format!("process {}", process.pid)),
            cores: process.cores,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Report {
    pub(crate) scenario: Scenario,
    pub(crate) environment: Environment,
    pub(crate) started_unix: u64,
    pub(crate) clock_error_us: u64,
    pub(crate) load: Load,
    pub(crate) phases: Vec<PhaseWindow>,
    pub(crate) invalid: Vec<String>,
    #[serde(default)]
    pub(crate) warnings: Vec<String>,
    pub(crate) lost_bots: BTreeMap<String, usize>,
    #[serde(default)]
    pub(crate) failed_attempts: BTreeMap<String, usize>,
    pub(crate) metrics: Metrics,
}

fn write_lines<T: Serialize>(path: &Path, rows: &[T]) -> anyhow::Result<()> {
    if rows.is_empty() {
        return Ok(());
    }
    let mut out = BufWriter::new(File::create(path)?);
    for row in rows {
        serde_json::to_writer(&mut out, row)?;
        out.write_all(b"\n")?;
    }
    Ok(out.flush()?)
}

impl Series {
    pub(crate) fn save(&self, out: &Path) -> anyhow::Result<()> {
        write_lines(&out.join("ticks.jsonl"), &self.server.ticks)?;
        write_lines(&out.join("resources.jsonl"), &self.server.resources)?;
        write_lines(&out.join("threads.jsonl"), &self.server.threads)?;
        write_lines(&out.join("spans.jsonl"), &self.server.spans.totals)?;
        write_lines(&out.join("long-spans.jsonl"), &self.server.spans.long)?;
        write_lines(&out.join("clients.jsonl"), &self.clients)?;
        write_lines(&out.join("joins.jsonl"), &self.joins)?;
        write_lines(&out.join("losses.jsonl"), &self.losses)?;
        write_lines(&out.join("probes.jsonl"), &self.probes)?;
        write_lines(&out.join("packets.jsonl"), &self.packets)
    }

    pub(crate) fn lost(&self) -> BTreeMap<String, usize> {
        counted(self.losses.iter().map(|loss| &loss.reason))
    }

    pub(crate) fn failed_attempts(&self) -> BTreeMap<String, usize> {
        counted(self.joins.iter().flat_map(|join| &join.failures))
    }
}

fn counted<'a>(reasons: impl Iterator<Item = &'a String>) -> BTreeMap<String, usize> {
    let mut counts = BTreeMap::new();
    for reason in reasons {
        *counts.entry(reason.clone()).or_default() += 1;
    }
    counts
}

const ROWS: [(&str, &str); 33] = [
    ("online at the end", "online.end"),
    ("ticks started", "ticks"),
    ("TPS, worst 1 s", "tps_1s.min"),
    ("MSPT mean", "mspt.mean"),
    ("MSPT p95", "mspt.p95"),
    ("MSPT p99", "mspt.p99"),
    ("MSPT max", "mspt.max"),
    ("whole work mean", "work.mean"),
    ("whole work p95", "work.p95"),
    ("whole work p99", "work.p99"),
    ("whole work max", "work.max"),
    ("whole work > 50 ms", "work.over_50"),
    ("whole work > 100 ms", "work.over_100"),
    ("flush max", "flush.max"),
    ("start to start p99", "interval.p99"),
    ("start to start max", "interval.max"),
    ("late start max", "late.max"),
    ("catch-up ticks", "catch_up_ticks"),
    ("hidden stalls", "hidden_stalls"),
    ("server answer p99", "answer_ms.p99"),
    ("egress Mbit/s", "egress_mbit"),
    ("egress peak 1 s", "egress_mbit_1s.max"),
    ("queued packets max", "queued_packets.max"),
    ("unsent KB max", "unsent_kb.max"),
    ("muxer lag ticks mean", "muxer_lag_ticks.mean"),
    ("muxer lag ticks max", "muxer_lag_ticks.max"),
    ("players seen, mean", "shown_players.mean"),
    ("players seen, max", "shown_players.max"),
    ("server cores", "server_cores"),
    ("generator cores", "generator_cores"),
    ("server RSS MB max", "server_rss_mb.max"),
    ("server files", "server_open_files"),
    ("late bot ticks %", "late_bot_ticks_percent"),
];

const JOIN_STAGES: [&str; 8] = [
    "start_lag_ms",
    "connected_ms",
    "login_ms",
    "configured_ms",
    "play_ms",
    "position_ms",
    "spawn_ms",
    "loaded_ms",
];

fn cell(value: Option<&f64>) -> String {
    match value {
        None => "-".to_owned(),
        Some(value) if value.fract() == 0.0 || value.abs() >= 1000.0 => format!("{value:.0}"),
        Some(value) => format!("{value:.1}"),
    }
}

pub(crate) fn table(metrics: &Metrics, phases: &[PhaseWindow]) -> Result<String, std::fmt::Error> {
    let mut text = String::new();
    write!(text, "{:<22}", "")?;
    for window in phases {
        write!(text, "{:>12}", window.phase.name())?;
    }
    writeln!(text)?;
    for (title, name) in ROWS {
        write!(text, "{title:<22}")?;
        for window in phases {
            let value = metrics.get(&format!("{}.{name}", window.phase.name()));
            write!(text, "{:>12}", cell(value))?;
        }
        writeln!(text)?;
    }
    for kind in ["join", "rejoin"] {
        let Some(planned) = metrics.get(&format!("{kind}.planned")) else {
            continue;
        };
        let loaded = cell(metrics.get(&format!("{kind}.loaded")));
        let failed = cell(metrics.get(&format!("{kind}.failed_attempts")));
        writeln!(
            text,
            "\n{kind}: {planned} planned, {loaded} loaded, {failed} failed attempts"
        )?;
        writeln!(
            text,
            "{:<22}{:>12}{:>12}{:>12}{:>12}",
            "ms after the plan", "p50", "p95", "p99", "max"
        )?;
        for stage in JOIN_STAGES {
            write!(text, "{stage:<22}")?;
            for share in ["p50", "p95", "p99", "max"] {
                let value = metrics.get(&format!("{kind}.{stage}.{share}"));
                write!(text, "{:>12}", cell(value))?;
            }
            writeln!(text)?;
        }
    }
    Ok(text)
}
