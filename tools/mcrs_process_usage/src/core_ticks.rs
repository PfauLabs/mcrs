#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct CoreTicks {
    pub(crate) user: u64,
    pub(crate) system: u64,
    pub(crate) nice: u64,
    pub(crate) idle: u64,
}
