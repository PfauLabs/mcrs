use crate::core_ticks::CoreTicks;
use crate::process_usage::{ProcessUsage, ThreadUsage};

pub fn process(_pid: i32) -> Option<ProcessUsage> {
    None
}

pub fn threads(_pid: i32) -> Vec<ThreadUsage> {
    Vec::new()
}

pub fn open_files(_pid: i32) -> Option<usize> {
    None
}

pub fn load_average() -> Option<[f64; 3]> {
    None
}

pub(crate) fn core_ticks() -> Option<Vec<CoreTicks>> {
    None
}

pub(crate) fn pids() -> Vec<i32> {
    Vec::new()
}

pub(crate) fn name(_pid: i32) -> Option<String> {
    None
}
