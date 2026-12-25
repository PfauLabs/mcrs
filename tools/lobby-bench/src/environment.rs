use std::process::Command;

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(crate) struct Environment {
    pub(crate) commit: String,
    pub(crate) has_local_changes: bool,
    pub(crate) rustc: String,
    pub(crate) features: Vec<String>,
    pub(crate) os: String,
    pub(crate) processor: String,
    pub(crate) cores: usize,
    pub(crate) accept_backlog: String,
    pub(crate) load_average: Option<[f64; 3]>,
}

fn output(program: &str, args: &[&str]) -> String {
    Command::new(program)
        .args(args)
        .output()
        .ok()
        .and_then(|output| String::from_utf8(output.stdout).ok())
        .map(|text| text.trim().to_owned())
        .unwrap_or_default()
}

pub(crate) fn read() -> Environment {
    let features = [
        ("spans", cfg!(feature = "spans")),
        ("tracy", cfg!(feature = "tracy")),
        ("count-allocations", cfg!(feature = "count-allocations")),
        ("debug-assertions", cfg!(debug_assertions)),
    ];
    let is_mac = cfg!(target_os = "macos");
    Environment {
        commit: output("git", &["rev-parse", "HEAD"]),
        has_local_changes: !output("git", &["status", "--porcelain", "-uno"]).is_empty(),
        rustc: output("rustc", &["-V"]),
        features: features
            .iter()
            .filter(|(_, on)| *on)
            .map(|(name, _)| (*name).to_owned())
            .collect(),
        os: output("uname", &["-srm"]),
        processor: if is_mac {
            output("sysctl", &["-n", "machdep.cpu.brand_string"])
        } else {
            output("sh", &["-c", "grep -m1 'model name' /proc/cpuinfo"])
        },
        cores: std::thread::available_parallelism().map_or(0, usize::from),
        accept_backlog: if is_mac {
            output("sysctl", &["-n", "kern.ipc.somaxconn"])
        } else {
            output("sh", &["-c", "cat /proc/sys/net/core/somaxconn"])
        },
        load_average: mcrs_process_usage::load_average(),
    }
}
