use crate::BlockPos;
use glam::IVec3;

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub struct BoundingBox {
    pub min: BlockPos,
    pub max: BlockPos,
}

impl BoundingBox {
    pub fn from_corners(a: BlockPos, b: BlockPos) -> Self {
        Self {
            min: a.min(*b).into(),
            max: a.max(*b).into(),
        }
    }

    pub fn inflated(self, amount: i32) -> Self {
        Self {
            min: (*self.min - IVec3::splat(amount)).into(),
            max: (*self.max + IVec3::splat(amount)).into(),
        }
    }

    pub fn union(self, other: Self) -> Self {
        Self {
            min: self.min.min(*other.min).into(),
            max: self.max.max(*other.max).into(),
        }
    }

    pub fn center(&self) -> BlockPos {
        (*self.min + (*self.max - *self.min + IVec3::ONE) / 2).into()
    }

    pub fn intersects(self, other: Self) -> bool {
        (self.max.cmpge(*other.min) & self.min.cmple(*other.max)).all()
    }

    pub fn contains(self, other: Self) -> bool {
        (other.min.cmpge(*self.min) & other.max.cmple(*self.max)).all()
    }

    pub fn is_inside(self, pos: BlockPos) -> bool {
        (pos.cmpge(*self.min) & pos.cmple(*self.max)).all()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cube(min: [i32; 3], max: [i32; 3]) -> BoundingBox {
        BoundingBox {
            min: IVec3::from_array(min).into(),
            max: IVec3::from_array(max).into(),
        }
    }

    #[test]
    fn a_position_on_a_face_is_inside() {
        let bounds = cube([0, 0, 0], [4, 4, 4]);
        assert!(bounds.is_inside(BlockPos::new(4, 0, 2)));
    }

    #[test]
    fn touching_boxes_intersect() {
        let bounds = cube([0, 0, 0], [4, 2, 4]);
        assert!(bounds.intersects(cube([4, 2, 4], [9, 9, 9])));
        assert!(!bounds.intersects(cube([5, 0, 0], [9, 9, 9])));
    }
}
