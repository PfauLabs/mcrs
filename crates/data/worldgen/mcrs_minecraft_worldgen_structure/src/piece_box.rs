use glam::IVec3;
use mcrs_minecraft_core::BoundingBox;
use mcrs_voxel::BlockPos;

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub struct PieceBox {
    pub min: BlockPos,
    pub max: BlockPos,
}

impl PieceBox {
    pub fn new(extent: BoundingBox) -> Self {
        Self {
            min: extent.min,
            max: extent.max,
        }
    }

    pub fn block_box(self) -> BoundingBox {
        BoundingBox {
            min: self.min,
            max: self.max,
        }
    }

    pub fn moved(self, delta: IVec3) -> Self {
        Self {
            min: (*self.min + delta).into(),
            max: (*self.max + delta).into(),
        }
    }

    pub fn height(self) -> i32 {
        self.max.y - self.min.y + 1
    }

    pub fn with_height(self, height: i32) -> Self {
        Self {
            min: self.min,
            max: BlockPos::new(self.max.x, self.min.y + height - 1, self.max.z),
        }
    }

    pub fn corners(self) -> [BlockPos; 8] {
        let (lo, hi) = (self.min, self.max);
        [
            BlockPos::new(lo.x, lo.y, lo.z),
            BlockPos::new(hi.x, lo.y, lo.z),
            BlockPos::new(lo.x, hi.y, lo.z),
            BlockPos::new(hi.x, hi.y, lo.z),
            BlockPos::new(lo.x, lo.y, hi.z),
            BlockPos::new(hi.x, lo.y, hi.z),
            BlockPos::new(lo.x, hi.y, hi.z),
            BlockPos::new(hi.x, hi.y, hi.z),
        ]
    }
}
