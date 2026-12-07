#[derive(Clone, Copy, Debug, Default)]
pub struct ProcessUsage {
    pub cpu_nanos: u64,
    pub rss_bytes: u64,
}
