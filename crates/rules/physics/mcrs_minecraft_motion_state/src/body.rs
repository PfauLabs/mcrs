use glam::DVec3;
use mcrs_voxel::BlockPos;

use crate::FluidContact;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BodyState {
    pub position: DVec3,
    pub velocity: DVec3,
    pub flags: MoveFlags,
    pub support: Option<BlockPos>,
    pub support_missed: bool,
    pub fall_distance: f64,
    pub stuck: DVec3,
    pub fluid: FluidContact,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct MoveFlags {
    pub on_ground: bool,
    pub horizontal_collision: bool,
    pub vertical_collision: bool,
    pub below_collision: bool,
    pub minor_collision: bool,
}

#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct OnGround(pub bool);
