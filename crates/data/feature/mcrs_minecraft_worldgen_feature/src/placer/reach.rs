use mcrs_voxel::{BlockPos, BoundingBox};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    Area,
    OutsideExtent,
    OutsideArea,
}

impl Reach {
    pub(crate) fn of(bounds: BoundingBox, at: BlockPos) -> Reach {
        let (min, max) = (bounds.min, bounds.max);
        if at.x < min.x || at.x > max.x || at.z < min.z || at.z > max.z {
            Reach::OutsideArea
        } else if at.y < min.y || at.y > max.y {
            Reach::OutsideExtent
        } else {
            Reach::Area
        }
    }
}
