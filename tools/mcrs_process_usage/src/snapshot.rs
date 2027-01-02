use std::collections::HashMap;
use std::time::Instant;

use crate::core_ticks::CoreTicks;
use crate::platform::{core_ticks, name, pids, process};
use serde::Serialize;

pub struct Snapshot {
    at: Instant,
    cores: Option<Vec<CoreTicks>>,
    processes: HashMap<i32, u64>,
}

#[derive(Debug, Serialize)]
pub struct CpuReport {
    pub per_core_percent: Vec<f64>,
    pub busy_cores: f64,
    pub server_cores: f64,
    pub harness_cores: f64,
    pub other_cores: f64,
    pub top_other_processes: Vec<OtherProcess>,
}

#[derive(Debug, Serialize)]
pub struct OtherProcess {
    pub pid: i32,
    pub name: Option<String>,
    pub cores: f64,
}

const TOP_OTHERS: usize = 6;

#[must_use]
pub fn snapshot() -> Snapshot {
    let processes = pids()
        .into_iter()
        .filter_map(|pid| Some((pid, process(pid)?.cpu_nanos)))
        .collect();
    Snapshot {
        at: Instant::now(),
        cores: core_ticks(),
        processes,
    }
}

#[must_use]
pub fn cpu_between(
    start: &Snapshot,
    end: &Snapshot,
    server_pid: i32,
    client_pids: &[i32],
) -> CpuReport {
    let seconds = end.at.duration_since(start.at).as_secs_f64().max(1e-9);
    let per_core_percent: Vec<f64> = start
        .cores
        .iter()
        .flatten()
        .zip(end.cores.iter().flatten())
        .map(|(before, after)| {
            let busy = (after.user + after.system + after.nice)
                .saturating_sub(before.user + before.system + before.nice);
            let idle = after.idle.saturating_sub(before.idle);
            round(busy as f64 * 100.0 / (busy + idle).max(1) as f64)
        })
        .collect();
    let busy_cores = per_core_percent.iter().sum::<f64>() / 100.0;
    let own_pid = std::process::id() as i32;
    let cores_of = |pid: i32| -> f64 {
        match (start.processes.get(&pid), end.processes.get(&pid)) {
            (Some(before), Some(after)) => after.saturating_sub(*before) as f64 / 1e9 / seconds,
            _ => 0.0,
        }
    };
    let server_cores = cores_of(server_pid);
    let harness_cores =
        cores_of(own_pid) + client_pids.iter().map(|pid| cores_of(*pid)).sum::<f64>();
    let mut others: Vec<OtherProcess> = end
        .processes
        .keys()
        .filter(|pid| **pid != server_pid && **pid != own_pid && !client_pids.contains(pid))
        .map(|pid| OtherProcess {
            pid: *pid,
            name: None,
            cores: cores_of(*pid),
        })
        .filter(|other| other.cores > 0.0)
        .collect();
    others.sort_by(|left, right| right.cores.total_cmp(&left.cores));
    others.truncate(TOP_OTHERS);
    for other in &mut others {
        other.name = name(other.pid);
        other.cores = round(other.cores);
    }
    CpuReport {
        busy_cores: round(busy_cores),
        server_cores: round(server_cores),
        harness_cores: round(harness_cores),
        other_cores: round((busy_cores - server_cores - harness_cores).max(0.0)),
        per_core_percent,
        top_other_processes: others,
    }
}

#[must_use]
pub fn round(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}
