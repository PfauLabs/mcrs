#[derive(Clone, Copy, Debug, Default)]
pub struct ProcessUsage {
    pub cpu_nanos: u64,
    pub rss_bytes: u64,
    pub private_bytes: u64,
}

#[derive(Clone, Debug, Default)]
pub struct ThreadUsage {
    pub id: u64,
    pub name: String,
    pub cpu_nanos: u64,
}
