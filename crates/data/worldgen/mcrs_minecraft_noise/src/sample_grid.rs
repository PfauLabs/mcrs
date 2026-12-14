use core::num::NonZeroU32;

use glam::IVec3;
use mcrs_minecraft_numeric::Divisor;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GridStep {
    pub x: Divisor<NonZeroU32>,
    pub y: Divisor<NonZeroU32>,
    pub z: Divisor<NonZeroU32>,
}

impl GridStep {
    pub const ONE: Self = Self::splat(Divisor::ONE);

    #[must_use]
    pub const fn splat(step: Divisor<NonZeroU32>) -> Self {
        Self {
            x: step,
            y: step,
            z: step,
        }
    }

    #[must_use]
    pub const fn of(step: IVec3) -> Option<Self> {
        match (
            Divisor::positive(step.x),
            Divisor::positive(step.y),
            Divisor::positive(step.z),
        ) {
            (Some(x), Some(y), Some(z)) => Some(Self { x, y, z }),
            _ => None,
        }
    }

    #[inline]
    #[must_use]
    pub const fn to_ivec3(self) -> IVec3 {
        IVec3::new(self.x.get(), self.y.get(), self.z.get())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SampleGrid {
    size: IVec3,
    min_block: IVec3,
    step: GridStep,
}

impl SampleGrid {
    pub fn new(size: IVec3, min_block: IVec3, step: GridStep) -> Self {
        assert!(
            size.x > 0 && size.y > 0 && size.z > 0,
            "size must be positive, was: {}x{}x{}",
            size.x,
            size.y,
            size.z
        );
        Self {
            size,
            min_block,
            step,
        }
    }

    pub fn dense(size: IVec3, min_block: IVec3) -> Self {
        Self::new(size, min_block, GridStep::ONE)
    }

    pub fn point(pos: IVec3) -> Self {
        Self::new(IVec3::ONE, pos, GridStep::ONE)
    }

    #[inline]
    pub fn size(&self) -> IVec3 {
        self.size
    }

    #[inline]
    pub fn min_block(&self) -> IVec3 {
        self.min_block
    }

    #[inline]
    pub fn step_block(&self) -> IVec3 {
        self.step.to_ivec3()
    }

    #[inline]
    pub fn step(&self) -> GridStep {
        self.step
    }

    #[inline]
    pub fn max_block(&self) -> IVec3 {
        self.min_block + self.size * self.step_block() - IVec3::ONE
    }

    #[inline]
    pub fn index_unchecked(&self, x: i32, y: i32, z: i32) -> usize {
        (y + (x + z * self.size.x) * self.size.y) as usize
    }

    #[inline]
    pub fn block_x(&self, x: i32) -> i32 {
        self.min_block.x + x * self.step.x.get()
    }

    #[inline]
    pub fn block_y(&self, y: i32) -> i32 {
        self.min_block.y + y * self.step.y.get()
    }

    #[inline]
    pub fn block_z(&self, z: i32) -> i32 {
        self.min_block.z + z * self.step.z.get()
    }

    #[inline]
    pub fn len(&self) -> usize {
        (self.size.x * self.size.y * self.size.z) as usize
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn index_of_block(&self, bx: i32, by: i32, bz: i32) -> Option<usize> {
        let r = IVec3::new(bx, by, bz) - self.min_block;
        if self.step == GridStep::ONE {
            let inside = r.x >= 0
                && r.y >= 0
                && r.z >= 0
                && r.x < self.size.x
                && r.y < self.size.y
                && r.z < self.size.z;
            return inside.then(|| self.index_unchecked(r.x, r.y, r.z));
        }
        let span = self.size * self.step_block();
        let inside = r.x >= 0
            && r.y >= 0
            && r.z >= 0
            && r.x < span.x
            && r.y < span.y
            && r.z < span.z
            && self.step.x.floor_mod(r.x) == 0
            && self.step.y.floor_mod(r.y) == 0
            && self.step.z.floor_mod(r.z) == 0;
        inside.then(|| {
            self.index_unchecked(
                self.step.x.floor_div(r.x),
                self.step.y.floor_div(r.y),
                self.step.z.floor_div(r.z),
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn index_is_y_fastest() {
        let v = SampleGrid::dense(IVec3::new(2, 3, 4), IVec3::ZERO);
        assert_eq!(v.index_unchecked(0, 0, 0), 0);
        assert_eq!(v.index_unchecked(0, 1, 0), 1, "Y is contiguous");
        assert_eq!(v.index_unchecked(1, 0, 0), 3);
        assert_eq!(v.index_unchecked(0, 0, 1), 6);
        assert_eq!(v.len(), 24);
    }

    #[test]
    fn index_of_block_dense() {
        let v = SampleGrid::dense(IVec3::new(2, 3, 4), IVec3::new(10, -64, 5));
        assert_eq!(v.index_of_block(10, -64, 5), Some(0));
        assert_eq!(
            v.index_of_block(11, -62, 8),
            Some(v.index_unchecked(1, 2, 3))
        );
        assert_eq!(v.index_of_block(9, -64, 5), None);
        assert_eq!(v.index_of_block(12, -64, 5), None);
    }

    #[test]
    fn index_of_block_rejects_off_lattice() {
        let v = SampleGrid::new(
            IVec3::new(2, 2, 2),
            IVec3::ZERO,
            GridStep::of(IVec3::new(4, 8, 4)).unwrap(),
        );
        assert_eq!(v.index_of_block(0, 0, 0), Some(0));
        assert_eq!(v.index_of_block(4, 8, 4), Some(v.index_unchecked(1, 1, 1)));
        assert_eq!(v.index_of_block(1, 0, 0), None, "off the step lattice");
        assert_eq!(v.index_of_block(8, 0, 0), None, "past the span");
    }

    #[test]
    fn index_of_block_handles_negative_relative_coords() {
        let v = SampleGrid::new(
            IVec3::new(2, 1, 1),
            IVec3::new(0, 0, 0),
            GridStep::of(IVec3::new(4, 1, 1)).unwrap(),
        );
        assert_eq!(v.index_of_block(-4, 0, 0), None);
    }
}
