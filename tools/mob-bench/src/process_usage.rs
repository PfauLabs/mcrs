#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ProcessUsage {
    pub cpu_nanos: u64,
    pub rss_bytes: u64,
}
