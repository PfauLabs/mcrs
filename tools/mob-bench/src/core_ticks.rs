#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct CoreTicks {
    pub user: u64,
    pub system: u64,
    pub nice: u64,
    pub idle: u64,
}
