use std::io;

use mcrs_metrics::Page;
use tokio::fs;

const CLOCK_TICKS_PER_SECOND: f64 = 100.0;

const MEMORY_ROWS: [(&str, &str); 4] = [
    ("RssAnon", "anonymous"),
    ("RssFile", "file"),
    ("RssShmem", "shared"),
    ("VmSwap", "swap"),
];

pub(crate) async fn write(page: &mut Page) -> io::Result<()> {
    write_status(page, &fs::read_to_string("/proc/self/status").await?);
    if let Some(seconds) = cpu_seconds(&fs::read_to_string("/proc/self/stat").await?) {
        page.counter(
            "process_cpu_seconds_total",
            "CPU time of the process, user and system.",
        )
        .value(seconds);
    }
    let mut descriptors = fs::read_dir("/proc/self/fd").await?;
    let mut open = 0u64;
    while descriptors.next_entry().await?.is_some() {
        open = open.saturating_add(1);
    }
    page.gauge("process_open_fds", "Open file descriptors.")
        .value(open);
    if let Some(limit) = open_files_limit(&fs::read_to_string("/proc/self/limits").await?) {
        page.gauge("process_max_fds", "Limit of open file descriptors.")
            .value(limit);
    }
    Ok(())
}

fn open_files_limit(limits: &str) -> Option<u64> {
    limits
        .lines()
        .find_map(|line| line.strip_prefix("Max open files"))?
        .split_whitespace()
        .next()?
        .parse()
        .ok()
}

fn write_status(page: &mut Page, status: &str) {
    let row = |name: &str| -> Option<u64> {
        status
            .lines()
            .find_map(|line| line.strip_prefix(name)?.strip_prefix(':'))?
            .split_whitespace()
            .next()?
            .parse()
            .ok()
    };
    let bytes = |name| row(name).map(|kibibytes| kibibytes.saturating_mul(1024));
    if let Some(resident) = bytes("VmRSS") {
        page.gauge("process_resident_memory_bytes", "Resident memory.")
            .value(resident);
    }
    let mut memory = page.gauge(
        "mcrs_process_memory_bytes",
        "Memory by kind. The heap is anonymous, the program file is file.",
    );
    for (name, kind) in MEMORY_ROWS {
        if let Some(bytes) = bytes(name) {
            memory.sample(&[("kind", kind)], bytes);
        }
    }
    if let Some(threads) = row("Threads") {
        page.gauge("process_threads", "Threads of the process.")
            .value(threads);
    }
}

fn cpu_seconds(stat: &str) -> Option<f64> {
    let (_, after_name) = stat.rsplit_once(')')?;
    let mut fields = after_name.split_whitespace().skip(11);
    let user: u64 = fields.next()?.parse().ok()?;
    let system: u64 = fields.next()?.parse().ok()?;
    Some(user.saturating_add(system) as f64 / CLOCK_TICKS_PER_SECOND)
}
