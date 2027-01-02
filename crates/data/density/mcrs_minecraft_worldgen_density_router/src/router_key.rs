#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct RouterKey {
    seed: u64,
}

impl RouterKey {
    pub(crate) fn new(seed: u64) -> Self {
        Self { seed }
    }
}
