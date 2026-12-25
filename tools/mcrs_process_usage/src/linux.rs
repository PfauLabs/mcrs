use std::fs;

use crate::core_ticks::CoreTicks;
use crate::process_usage::{ProcessUsage, ThreadUsage};

const NANOS_PER_SECOND: u64 = 1_000_000_000;

fn ticks_to_nanos(ticks: u64) -> u64 {
    // SAFETY: `sysconf` reads a constant of the system and takes no pointer.
    let per_second = unsafe { libc::sysconf(libc::_SC_CLK_TCK) };
    let per_second = u64::try_from(per_second).unwrap_or(100).max(1);
    ticks.saturating_mul(NANOS_PER_SECOND / per_second)
}

fn cpu_nanos(stat: &str) -> Option<u64> {
    let (_, fields) = stat.rsplit_once(')')?;
    let mut fields = fields.split_whitespace().skip(11);
    let user: u64 = fields.next()?.parse().ok()?;
    let system: u64 = fields.next()?.parse().ok()?;
    Some(ticks_to_nanos(user.saturating_add(system)))
}

fn exact_cpu_nanos(folder: &str) -> Option<u64> {
    let text = fs::read_to_string(format!("{folder}/schedstat")).ok()?;
    text.split_whitespace().next()?.parse().ok()
}

fn memory_row(status: &str, name: &str) -> Option<u64> {
    let row = status
        .lines()
        .find_map(|line| line.strip_prefix(name)?.strip_prefix(':'))?;
    let kibibytes: u64 = row.split_whitespace().next()?.parse().ok()?;
    Some(kibibytes.saturating_mul(1024))
}

pub fn process(pid: i32) -> Option<ProcessUsage> {
    let stat = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let status = fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
    Some(ProcessUsage {
        cpu_nanos: cpu_nanos(&stat)?,
        rss_bytes: memory_row(&status, "VmRSS").unwrap_or(0),
        private_bytes: memory_row(&status, "RssAnon").unwrap_or(0),
    })
}

pub fn threads(pid: i32) -> Vec<ThreadUsage> {
    let Ok(tasks) = fs::read_dir(format!("/proc/{pid}/task")) else {
        return Vec::new();
    };
    tasks
        .filter_map(|task| {
            let id: u64 = task.ok()?.file_name().to_str()?.parse().ok()?;
            let folder = format!("/proc/{pid}/task/{id}");
            let cpu_nanos = exact_cpu_nanos(&folder)
                .or_else(|| cpu_nanos(&fs::read_to_string(format!("{folder}/stat")).ok()?))?;
            let name = fs::read_to_string(format!("{folder}/comm")).ok()?;
            Some(ThreadUsage {
                id,
                name: name.trim().to_owned(),
                cpu_nanos,
            })
        })
        .collect()
}

pub fn open_files(pid: i32) -> Option<usize> {
    Some(fs::read_dir(format!("/proc/{pid}/fd")).ok()?.count())
}

pub fn load_average() -> Option<[f64; 3]> {
    let text = fs::read_to_string("/proc/loadavg").ok()?;
    let mut values = text.split_whitespace().map(str::parse);
    let mut next = || values.next()?.ok();
    Some([next()?, next()?, next()?])
}

pub(crate) fn core_ticks() -> Option<Vec<CoreTicks>> {
    let stat = fs::read_to_string("/proc/stat").ok()?;
    stat.lines()
        .filter(|line| line.starts_with("cpu") && !line.starts_with("cpu "))
        .map(ticks_of_core)
        .collect()
}

fn ticks_of_core(row: &str) -> Option<CoreTicks> {
    let mut fields = row.split_whitespace().skip(1).map(str::parse::<u64>);
    let mut next = || fields.next()?.ok();
    let (user, nice, system, idle, waiting) = (next()?, next()?, next()?, next()?, next()?);
    Some(CoreTicks {
        user,
        system,
        nice,
        idle: idle.saturating_add(waiting),
    })
}

pub(crate) fn pids() -> Vec<i32> {
    let Ok(entries) = fs::read_dir("/proc") else {
        return Vec::new();
    };
    entries
        .filter_map(|entry| entry.ok()?.file_name().to_str()?.parse().ok())
        .collect()
}

pub(crate) fn name(pid: i32) -> Option<String> {
    let name = fs::read_to_string(format!("/proc/{pid}/comm")).ok()?;
    Some(name.trim().to_owned())
}
