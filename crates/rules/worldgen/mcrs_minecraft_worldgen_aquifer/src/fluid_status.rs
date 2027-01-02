use mcrs_minecraft_chunk::VoxelId;

pub(crate) const AIR: VoxelId = VoxelId(0);
pub const WAY_BELOW_MIN_Y: i32 = -2032 << 4;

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

#[derive(Clone, Copy, Debug)]
pub(crate) struct Window {
    pub lmax: i32,
    pub lmin: i32,
    pub one_type: Option<VoxelId>,
}

impl Window {
    pub(crate) fn of(status: FluidStatus) -> Self {
        Self {
            lmax: status.level,
            lmin: status.level,
            one_type: (status.level != WAY_BELOW_MIN_Y).then_some(status.fluid),
        }
    }

    pub(crate) fn merge(self, other: Self) -> Self {
        Self {
            lmax: self.lmax.max(other.lmax),
            lmin: self.lmin.min(other.lmin),
            one_type: agree(self.one_type, other.one_type),
        }
    }

    pub(crate) fn uniform(self) -> Option<FluidStatus> {
        let fluid = self.one_type?;
        (self.lmin == self.lmax).then_some(FluidStatus {
            level: self.lmin,
            fluid,
        })
    }
}

fn agree(left: Option<VoxelId>, right: Option<VoxelId>) -> Option<VoxelId> {
    if left == right { left } else { None }
}
