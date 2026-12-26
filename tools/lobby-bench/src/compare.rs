use std::path::{Path, PathBuf};

use anyhow::{Context, bail};

use crate::metrics::Metrics;
use crate::report::Report;

const LEAST_RUNS: usize = 3;
const LEAST_CHANGE: f64 = 0.03;

const COMPARED: [&str; 24] = [
    "burst.mspt.mean",
    "burst.work.mean",
    "burst.work.p95",
    "burst.work.p99",
    "burst.work.max",
    "burst.work.over_50",
    "burst.work.over_100",
    "burst.flush.mean",
    "burst.flush.max",
    "burst.interval.max",
    "burst.server_cpu_ms",
    "burst.server_rss_mb.max",
    "burst.egress_mb",
    "drain.work.max",
    "steady.mspt.mean",
    "steady.work.mean",
    "steady.work.p99",
    "steady.work.max",
    "steady.server_cores",
    "steady.egress_mbit",
    "disconnect.work.max",
    "recovery.work.max",
    "join.position_ms.p95",
    "join.loaded_ms.p95",
];

struct Runs {
    name: String,
    reports: Vec<Report>,
}

fn reports(path: &Path) -> anyhow::Result<Vec<PathBuf>> {
    if path.is_file() {
        return Ok(vec![path.to_owned()]);
    }
    if path.join("report.json").is_file() {
        return Ok(vec![path.join("report.json")]);
    }
    let mut found = Vec::new();
    for entry in std::fs::read_dir(path).with_context(|| path.display().to_string())? {
        let report = entry?.path().join("report.json");
        if report.is_file() {
            found.push(report);
        }
    }
    found.sort_unstable();
    Ok(found)
}

impl Runs {
    fn read(path: &Path) -> anyhow::Result<Self> {
        let mut all = Vec::new();
        for file in reports(path)? {
            all.push(serde_json::from_str(&std::fs::read_to_string(file)?)?);
        }
        if all.is_empty() {
            bail!("no report in {}", path.display());
        }
        Ok(Self {
            name: path.display().to_string(),
            reports: all,
        })
    }

    fn values(&self, metric: &str) -> Vec<f64> {
        let mut values: Vec<f64> = self
            .reports
            .iter()
            .filter(|report| report.invalid.is_empty())
            .filter_map(|report| report.metrics.get(metric).copied())
            .collect();
        values.sort_unstable_by(f64::total_cmp);
        values
    }
}

pub(crate) fn median(sorted: &[f64]) -> Option<f64> {
    sorted.get(sorted.len() / 2).copied()
}

fn verdict(before: &[f64], after: &[f64]) -> &'static str {
    if before.len() < LEAST_RUNS || after.len() < LEAST_RUNS {
        return "too few runs";
    }
    let (Some(was), Some(is)) = (median(before), median(after)) else {
        return "no data";
    };
    let apart = |low: &[f64], high: &[f64]| low.last() < high.first();
    if (is - was).abs() <= was.abs() * LEAST_CHANGE {
        "same"
    } else if apart(after, before) {
        "lower"
    } else if apart(before, after) {
        "HIGHER"
    } else {
        "within the noise"
    }
}

fn span(values: &[f64]) -> String {
    match (values.first(), median(values), values.last()) {
        (Some(low), Some(mid), Some(high)) => format!("{mid:.1} [{low:.1}..{high:.1}]"),
        _ => "-".to_owned(),
    }
}

pub(crate) fn compare(before: &Path, after: &Path, fail_on: &[String]) -> anyhow::Result<()> {
    let before = Runs::read(before)?;
    let after = Runs::read(after)?;
    let scenario = |runs: &Runs| runs.reports.first().map(|report| report.scenario.clone());
    if scenario(&before) != scenario(&after) {
        println!("NOTE: the two sides ran different scenarios");
    }
    for runs in [&before, &after] {
        let valid = runs.reports.iter().filter(|run| run.invalid.is_empty());
        let (valid, all) = (valid.count(), runs.reports.len());
        println!("{}: {valid} valid of {all} runs", runs.name);
    }
    println!(
        "\n{:<28}{:>30}{:>30}{:>9}  verdict",
        "median [min..max]", "before", "after", "change"
    );
    let extra = fail_on
        .iter()
        .map(String::as_str)
        .filter(|name| !COMPARED.contains(name));
    let mut worse = Vec::new();
    for metric in COMPARED.into_iter().chain(extra) {
        let (was, is) = (before.values(metric), after.values(metric));
        let change = match (median(&was), median(&is)) {
            (Some(was), Some(is)) if was != 0.0 => format!("{:+.0}%", (is / was - 1.0) * 100.0),
            _ => "-".to_owned(),
        };
        let verdict = verdict(&was, &is);
        println!(
            "{metric:<28}{:>30}{:>30}{change:>9}  {verdict}",
            span(&was),
            span(&is)
        );
        if verdict == "HIGHER" && fail_on.iter().any(|name| name == metric) {
            worse.push(metric);
        }
    }
    if !worse.is_empty() {
        bail!("worse than before: {}", worse.join(", "));
    }
    Ok(())
}

pub(crate) fn medians(runs: &[Report]) -> Metrics {
    let mut all = Metrics::new();
    let names = runs.iter().flat_map(|run| run.metrics.keys());
    for name in names {
        if all.contains_key(name) {
            continue;
        }
        let mut values: Vec<f64> = runs
            .iter()
            .filter_map(|run| run.metrics.get(name).copied())
            .collect();
        values.sort_unstable_by(f64::total_cmp);
        if let Some(value) = median(&values) {
            all.insert(name.clone(), value);
        }
    }
    all
}
