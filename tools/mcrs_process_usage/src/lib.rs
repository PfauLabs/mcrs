mod core_ticks;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
mod process_usage;
mod snapshot;
mod unix_now;
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
mod unmeasured;

#[cfg(target_os = "linux")]
use linux as platform;
#[cfg(target_os = "macos")]
use macos as platform;
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
use unmeasured as platform;

pub use platform::{load_average, open_files, process, threads};
pub use process_usage::{ProcessUsage, ThreadUsage};
pub use snapshot::{CpuReport, OtherProcess, Snapshot, cpu_between, round, snapshot};
pub use unix_now::unix_now;
