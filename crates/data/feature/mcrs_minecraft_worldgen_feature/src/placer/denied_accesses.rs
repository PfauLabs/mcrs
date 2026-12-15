use mcrs_minecraft_volume::Denied;
use mcrs_voxel::BlockPos;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccessKind {
    Read,
    Write,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeniedAccess {
    pub at: BlockPos,
    pub kind: AccessKind,
    pub why: Denied,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DeniedAccesses {
    count: u32,
    first: Option<DeniedAccess>,
}

impl DeniedAccesses {
    pub fn record(&mut self, at: BlockPos, kind: AccessKind, why: Denied) {
        self.count = self.count.saturating_add(1);
        self.first.get_or_insert(DeniedAccess { at, kind, why });
    }

    pub fn count(&self) -> u32 {
        self.count
    }

    pub fn first(&self) -> Option<DeniedAccess> {
        self.first
    }
}
