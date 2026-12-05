use mcrs_minecraft_chunk::VoxelId;

pub(crate) const AIR: VoxelId = VoxelId(0);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FluidStatus {
    pub level: i32,
    pub fluid: VoxelId,
}

impl FluidStatus {
    #[inline]
    pub fn at(self, y: i32) -> VoxelId {
        if y < self.level { self.fluid } else { AIR }
    }
}
