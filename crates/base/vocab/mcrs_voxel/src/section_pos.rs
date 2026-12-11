use crate::BlockPos;
use crate::BoundingBox;
use crate::LocalPos;
use core::fmt::Display;
use core::hash::{Hash, Hasher};
use glam::DVec3;
use glam::IVec3;

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
pub struct SectionPos(pub IVec3);

impl core::ops::Deref for SectionPos {
    type Target = IVec3;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl core::ops::DerefMut for SectionPos {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl Display for SectionPos {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "({}:{}:{})", self.x, self.y, self.z)
    }
}

impl SectionPos {
    pub const BITS: usize = 4;
    pub const SIZE: usize = 1 << Self::BITS;
    pub const MASK: usize = Self::SIZE - 1;
    pub const AREA: usize = Self::SIZE * Self::SIZE;

    pub fn new(x: i32, y: i32, z: i32) -> Self {
        Self(IVec3::new(x, y, z))
    }

    #[must_use]
    pub fn min_block(self) -> BlockPos {
        BlockPos::new(
            self.x << Self::BITS,
            self.y << Self::BITS,
            self.z << Self::BITS,
        )
    }

    #[must_use]
    pub fn block_at(self, local: LocalPos) -> BlockPos {
        let axis = |section: i32, offset: u8| section.wrapping_shl(4) | i32::from(offset);
        BlockPos::new(
            axis(self.x, local.x()),
            axis(self.y, local.y()),
            axis(self.z, local.z()),
        )
    }

    #[must_use]
    pub fn blocks(self) -> BoundingBox {
        let min = self.min_block();
        BoundingBox {
            min,
            max: (*min + IVec3::splat(Self::MASK as i32)).into(),
        }
    }

    #[must_use]
    pub fn intersects(self, bounds: BoundingBox) -> bool {
        self.axes_against(bounds, |first, last, lo, hi| first <= hi && last >= lo)
    }

    #[must_use]
    pub fn is_inside(self, bounds: BoundingBox) -> bool {
        self.axes_against(bounds, |first, last, lo, hi| first >= lo && last <= hi)
    }

    fn axes_against<T>(self, bounds: BoundingBox, test: T) -> bool
    where
        T: Fn(i64, i64, i64, i64) -> bool,
    {
        let axis = |section: i32, lo: i32, hi: i32| {
            let first = i64::from(section).wrapping_mul(Self::SIZE as i64);
            let last = first.wrapping_add(Self::MASK as i64);
            lo <= hi && test(first, last, i64::from(lo), i64::from(hi))
        };
        axis(self.x, bounds.min.x, bounds.max.x)
            && axis(self.y, bounds.min.y, bounds.max.y)
            && axis(self.z, bounds.min.z, bounds.max.z)
    }
}

impl Hash for SectionPos {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.x.hash(state);
        self.y.hash(state);
        self.z.hash(state);
    }
}

impl From<DVec3> for SectionPos {
    fn from(pos: DVec3) -> Self {
        let pos = pos.floor();
        Self::new(
            (pos.x as i32) >> SectionPos::BITS,
            (pos.y as i32) >> SectionPos::BITS,
            (pos.z as i32) >> SectionPos::BITS,
        )
    }
}

impl From<BlockPos> for SectionPos {
    fn from(pos: BlockPos) -> Self {
        Self::new(
            pos.x >> SectionPos::BITS,
            pos.y >> SectionPos::BITS,
            pos.z >> SectionPos::BITS,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_section_spans_sixteen_blocks_on_negative_coordinates_too() {
        let bounds = SectionPos::new(-1, 0, 2).blocks();
        assert_eq!(
            bounds,
            BoundingBox {
                min: BlockPos::new(-16, 0, 32),
                max: BlockPos::new(-1, 15, 47),
            }
        );
    }
}
