use core::ops::RangeInclusive;

use glam::DVec3;
use mcrs_voxel::BlockPos;

use crate::GroundCell;

pub trait GoalWorld {
    fn build_height(&self) -> RangeInclusive<i32>;

    fn cell(&self, at: BlockPos) -> GroundCell;

    fn line_of_sight(&self, from: DVec3, to: DVec3) -> bool;
}
