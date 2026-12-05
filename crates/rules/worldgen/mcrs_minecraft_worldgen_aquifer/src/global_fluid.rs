use crate::fluid_status::FluidStatus;
use mcrs_minecraft_chunk::VoxelId;

#[derive(Clone, Copy, Debug)]
pub(crate) struct GlobalFluid {
    pub sea: FluidStatus,
    pub lava: FluidStatus,
    pub floor: i32,
    pub lava_below: i32,
}

impl GlobalFluid {
    pub fn new(sea_level: i32, default_fluid: VoxelId, lava: VoxelId) -> Self {
        let floor = sea_level.min(-54);
        Self {
            sea: FluidStatus {
                level: sea_level,
                fluid: default_fluid,
            },
            lava: FluidStatus {
                level: -54,
                fluid: lava,
            },
            floor,
            lava_below: if default_fluid == lava {
                sea_level
            } else {
                floor
            },
        }
    }

    #[inline]
    pub fn at(&self, y: i32) -> FluidStatus {
        if y < self.floor { self.lava } else { self.sea }
    }
}
