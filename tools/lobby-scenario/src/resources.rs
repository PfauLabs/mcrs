use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use crate::clock::Clock;
use crate::records::{ResourceSample, ThreadGroup, ThreadSample};

const SAMPLE_EVERY: Duration = Duration::from_millis(100);
const THREADS_EVERY: usize = 10;

#[derive(Default)]
pub struct Resources {
    pub samples: Vec<ResourceSample>,
    pub threads: Vec<ThreadSample>,
}

pub type SharedResources = Arc<Mutex<Resources>>;

pub fn sample_in_background(clock: Clock) -> std::io::Result<SharedResources> {
    let resources = SharedResources::default();
    let shared = Arc::clone(&resources);
    std::thread::Builder::new()
        .name("bench-resources".to_owned())
        .spawn(move || {
            let mut turn = 0usize;
            loop {
                let sample = own_usage(clock);
                let threads = turn
                    .is_multiple_of(THREADS_EVERY)
                    .then(|| own_threads(clock));
                {
                    let mut resources = shared.lock().unwrap_or_else(PoisonError::into_inner);
                    resources.samples.extend(sample);
                    resources.threads.extend(threads);
                }
                turn = turn.wrapping_add(1);
                std::thread::sleep(SAMPLE_EVERY);
            }
        })?;
    Ok(resources)
}

fn own_pid() -> i32 {
    i32::try_from(std::process::id()).unwrap_or(0)
}

pub fn own_usage(clock: Clock) -> Option<ResourceSample> {
    let usage = mcrs_process_usage::process(own_pid())?;
    let heap = mcrs_test_alloc::process_totals();
    Some(ResourceSample {
        at_us: clock.now(),
        cpu_us: usage.cpu_nanos / 1000,
        rss_bytes: usage.rss_bytes,
        private_bytes: usage.private_bytes,
        allocations: heap.allocations,
        allocated_bytes: heap.bytes,
    })
}

fn own_threads(clock: Clock) -> ThreadSample {
    let threads = mcrs_process_usage::threads(own_pid());
    let mut groups: BTreeMap<String, ThreadGroup> = BTreeMap::new();
    for thread in &threads {
        let name = group_of(&thread.name);
        let group = groups.entry(name.clone()).or_insert(ThreadGroup {
            name,
            ..ThreadGroup::default()
        });
        group.threads += 1;
        group.cpu_us += thread.cpu_nanos / 1000;
    }
    ThreadSample {
        at_us: clock.now(),
        threads: u32::try_from(threads.len()).unwrap_or(u32::MAX),
        open_files: mcrs_process_usage::open_files(own_pid())
            .and_then(|files| u32::try_from(files).ok())
            .unwrap_or(0),
        by_name: groups.into_values().collect(),
    }
}

fn group_of(name: &str) -> String {
    let name = name.trim_end_matches(|last: char| last.is_ascii_digit() || " ()-_".contains(last));
    if name.is_empty() {
        "unnamed".to_owned()
    } else {
        name.to_owned()
    }
}
