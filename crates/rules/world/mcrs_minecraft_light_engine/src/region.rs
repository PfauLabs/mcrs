use mcrs_minecraft_core::BoundingBox;
use mcrs_voxel::{BlockPos, SectionPos};

pub const INFLUENCE_RADIUS: i32 = 15;

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub(crate) enum Change {
    Rewrite,
    Load,
    Raise,
}

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum SectionErase {
    None,
    All,
    Partial,
}

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub struct Influence {
    pub core: BoundingBox,
    pub(crate) change: Change,
}

impl Influence {
    pub fn new(core: BoundingBox) -> Self {
        Self {
            core,
            change: Change::Rewrite,
        }
    }

    pub(crate) fn loaded(section: SectionPos) -> Self {
        Self {
            core: BoundingBox::of_section(section),
            change: Change::Load,
        }
    }

    pub(crate) fn raised(core: BoundingBox) -> Self {
        Self {
            core,
            change: Change::Raise,
        }
    }

    pub fn around(pos: BlockPos) -> Self {
        Self::new(BoundingBox::point(pos))
    }

    pub fn contains(&self, pos: BlockPos) -> bool {
        distance(self.core, pos) <= INFLUENCE_RADIUS
    }

    pub(crate) fn encloses(&self, section: BoundingBox) -> bool {
        let farthest = |min: i32, max: i32, near: i32, far: i32| {
            axis_distance(min, max, near).max(axis_distance(min, max, far))
        };
        let core = self.core;
        farthest(core.min.x, core.max.x, section.min.x, section.max.x)
            + farthest(core.min.y, core.max.y, section.min.y, section.max.y)
            + farthest(core.min.z, core.max.z, section.min.z, section.max.z)
            <= INFLUENCE_RADIUS
    }

    pub fn bounds(&self) -> BoundingBox {
        self.core.inflated(INFLUENCE_RADIUS)
    }

    pub(crate) fn marking_cost(&self) -> u64 {
        cells(self.bounds())
    }
}

fn axis_distance(min: i32, max: i32, at: i32) -> i32 {
    (min - at).max(0) + (at - max).max(0)
}

fn axis_cells(min: i32, max: i32) -> u64 {
    (i64::from(max) - i64::from(min) + 1).max(0).unsigned_abs()
}

fn cells(region: BoundingBox) -> u64 {
    axis_cells(region.min.x, region.max.x)
        .saturating_mul(axis_cells(region.min.y, region.max.y))
        .saturating_mul(axis_cells(region.min.z, region.max.z))
}

fn distance(core: BoundingBox, pos: BlockPos) -> i32 {
    axis_distance(core.min.x, core.max.x, pos.x)
        + axis_distance(core.min.y, core.max.y, pos.y)
        + axis_distance(core.min.z, core.max.z, pos.z)
}

#[derive(Clone, Debug)]
pub enum ErasePlan {
    Everything(BoundingBox),
    Selective(Regions),
    Inserted(Insertion),
}

impl ErasePlan {
    pub fn covers(&self, pos: BlockPos) -> bool {
        match self {
            ErasePlan::Everything(bounds) => bounds.is_inside(pos),
            ErasePlan::Selective(regions) => regions.contains(pos),
            ErasePlan::Inserted(_) => false,
        }
    }

    pub fn meets(&self, section: BoundingBox) -> SectionErase {
        match self {
            ErasePlan::Everything(bounds) => {
                if bounds.contains(section) {
                    SectionErase::All
                } else if bounds.intersects(section) {
                    SectionErase::Partial
                } else {
                    SectionErase::None
                }
            }
            ErasePlan::Selective(regions) => regions.meets(section),
            ErasePlan::Inserted(insertion) => insertion.meets(section),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Insertion {
    loaded: Vec<BoundingBox>,
    raised: Vec<BoundingBox>,
}

impl Insertion {
    fn meets(&self, section: BoundingBox) -> SectionErase {
        if self.loaded.iter().any(|loaded| loaded.contains(section)) {
            SectionErase::All
        } else {
            SectionErase::None
        }
    }

    pub(crate) fn raises(&self, section: BoundingBox) -> bool {
        self.raised.iter().any(|raised| raised.intersects(section))
    }
}

#[derive(Clone, Debug, Default)]
pub struct Regions {
    influences: Vec<Influence>,
}

impl Regions {
    pub fn push(&mut self, influence: Influence) {
        self.influences.push(influence);
    }

    pub fn bounds(&self) -> Option<BoundingBox> {
        self.influences
            .iter()
            .map(Influence::bounds)
            .reduce(BoundingBox::union)
    }

    pub fn erase_plan(self, area_cells: u64, influenced: BoundingBox) -> ErasePlan {
        if self
            .influences
            .iter()
            .all(|influence| influence.change != Change::Rewrite)
        {
            let mut insertion = Insertion::default();
            for influence in &self.influences {
                match influence.change {
                    Change::Load => insertion.loaded.push(influence.core),
                    Change::Raise => insertion.raised.push(influence.core),
                    Change::Rewrite => {}
                }
            }
            return ErasePlan::Inserted(insertion);
        }
        let marking_cost: u64 = self.influences.iter().map(Influence::marking_cost).sum();
        if marking_cost >= area_cells {
            ErasePlan::Everything(influenced)
        } else {
            ErasePlan::Selective(self)
        }
    }

    fn contains(&self, pos: BlockPos) -> bool {
        self.influences.iter().any(|i| i.contains(pos))
    }

    fn meets(&self, section: BoundingBox) -> SectionErase {
        let mut touched = false;
        for influence in &self.influences {
            if !influence.bounds().intersects(section) {
                continue;
            }
            if influence.encloses(section) {
                return SectionErase::All;
            }
            touched = true;
        }
        if touched {
            SectionErase::Partial
        } else {
            SectionErase::None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cube(min: [i32; 3], max: [i32; 3]) -> BoundingBox {
        BoundingBox {
            min: BlockPos::new(min[0], min[1], min[2]),
            max: BlockPos::new(max[0], max[1], max[2]),
        }
    }

    #[test]
    fn the_distance_is_the_sum_of_the_gaps_on_each_axis() {
        assert_eq!(
            distance(cube([0, 0, 0], [4, 4, 4]), BlockPos::new(6, -1, 2)),
            3
        );
    }

    #[test]
    fn one_block_costs_the_cells_of_its_reach() {
        assert_eq!(
            Influence::around(BlockPos::new(-3, 64, 7)).marking_cost(),
            31 * 31 * 31
        );
    }

    #[test]
    fn a_section_is_enclosed_when_its_farthest_corner_is_in_reach() {
        let section = BoundingBox::of_section(SectionPos::new(1, 0, 0));
        for (core, enclosed) in [
            (cube([0, 0, 0], [16, 15, 15]), true),
            (cube([-1, 0, 0], [15, 15, 15]), false),
            (cube([31, 0, 0], [47, 15, 15]), true),
            (cube([32, 0, 0], [47, 15, 15]), false),
        ] {
            assert_eq!(Influence::new(core).encloses(section), enclosed, "{core:?}");
        }
    }
}
