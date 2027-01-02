use mcrs_voxel::BlockPos;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DeniedAccesses {
    first: Option<BlockPos>,
}

impl DeniedAccesses {
    pub(crate) fn record(&mut self, at: BlockPos) {
        self.first.get_or_insert(at);
    }

    pub fn first(&self) -> Option<BlockPos> {
        self.first
    }
}
