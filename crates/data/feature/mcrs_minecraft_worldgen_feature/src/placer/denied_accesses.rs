use mcrs_voxel::BlockPos;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DeniedAccesses {
    count: u32,
    first: Option<BlockPos>,
}

impl DeniedAccesses {
    pub fn record(&mut self, at: BlockPos) {
        self.count = self.count.saturating_add(1);
        self.first.get_or_insert(at);
    }

    pub fn count(&self) -> u32 {
        self.count
    }

    pub fn first(&self) -> Option<BlockPos> {
        self.first
    }
}
