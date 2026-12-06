use mcrs_minecraft_core::BoundingBox;
use mcrs_voxel::SectionPos;

use crate::level::{LightBounds, SECTION_WIDTH};

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub struct FieldArea {
    pub(crate) min: SectionPos,
    pub(crate) max: SectionPos,
}

impl FieldArea {
    #[must_use]
    pub fn covering(blocks: BoundingBox) -> Self {
        Self {
            min: SectionPos::from(blocks.min),
            max: SectionPos::from(blocks.max),
        }
    }

    #[must_use]
    pub fn overlaps(self, other: Self) -> bool {
        (self.max.cmpge(*other.min) & self.min.cmple(*other.max)).all()
    }

    #[must_use]
    pub fn cells(self) -> u64 {
        block_side(self.min.x, self.max.x)
            .saturating_mul(block_side(self.min.y, self.max.y))
            .saturating_mul(block_side(self.min.z, self.max.z))
    }

    pub(crate) fn within(self, bounds: LightBounds) -> Self {
        let sections = bounds.light_sections();
        Self {
            min: SectionPos::new(self.min.x, self.min.y.max(*sections.start()), self.min.z),
            max: SectionPos::new(self.max.x, self.max.y.min(*sections.end()), self.max.z),
        }
    }

    pub(crate) fn height(self) -> u64 {
        section_side(self.min.y, self.max.y).unsigned_abs()
    }
}

fn section_side(min: i32, max: i32) -> i64 {
    (i64::from(max) - i64::from(min) + 1).max(0)
}

fn block_side(min: i32, max: i32) -> u64 {
    (section_side(min, max) * i64::from(SECTION_WIDTH)).unsigned_abs()
}

#[cfg(test)]
mod tests {
    use mcrs_voxel::BlockPos;

    use super::*;

    #[test]
    fn covering_rounds_both_corners_outward() {
        let area = FieldArea::covering(BoundingBox {
            min: BlockPos::new(-1, 3, 17),
            max: BlockPos::new(0, 20, 17),
        });
        assert_eq!(area.min, SectionPos::new(-1, 0, 1));
        assert_eq!(area.max, SectionPos::new(0, 1, 1));
        assert_eq!(area.cells(), 16384);
    }

    #[test]
    fn an_area_above_the_light_range_has_no_cells() {
        let area = FieldArea::covering(BoundingBox {
            min: BlockPos::new(0, 160, 0),
            max: BlockPos::new(15, 175, 15),
        })
        .within(LightBounds::new(0, 7));
        assert_eq!(area.height(), 0);
        assert_eq!(area.cells(), 0);
    }
}
