use mcrs_minecraft_volume::Denied;
use mcrs_voxel::BlockPos;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeniedWrite {
    pub at: BlockPos,
    pub why: Denied,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DeniedWrites {
    count: u32,
    first: Option<DeniedWrite>,
}

impl DeniedWrites {
    pub fn record(&mut self, at: BlockPos, why: Denied) {
        self.count = self.count.saturating_add(1);
        self.first.get_or_insert(DeniedWrite { at, why });
    }

    pub fn merge(&mut self, other: DeniedWrites) {
        self.count = self.count.saturating_add(other.count);
        if self.first.is_none() {
            self.first = other.first;
        }
    }

    pub fn count(&self) -> u32 {
        self.count
    }

    pub fn first(&self) -> Option<DeniedWrite> {
        self.first
    }
}
