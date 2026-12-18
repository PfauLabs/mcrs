use glam::DVec3;
use mcrs_voxel::BlockPos;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Body {
    pub position: DVec3,
    pub velocity: DVec3,
    pub flags: MoveFlags,
    pub support: Option<BlockPos>,
    pub support_missed: bool,
    pub fall_distance: f64,
    pub stuck: DVec3,
    pub in_water: bool,
    pub in_lava: bool,
    pub eyes_in_water: bool,
    pub eyes_in_lava: bool,
    pub water_height: f64,
    pub lava_height: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct MoveFlags {
    pub on_ground: bool,
    pub horizontal_collision: bool,
    pub vertical_collision: bool,
    pub below_collision: bool,
    pub minor_collision: bool,
}
