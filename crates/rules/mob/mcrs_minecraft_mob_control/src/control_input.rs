use glam::DVec3;
use mcrs_minecraft_motion_state::OrientationState;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ControlInput {
    pub tick: u64,
    pub position: DVec3,
    pub rotations: OrientationState,
    pub shape: MobShape,
    pub flags: MobStateFlags,
    pub sideways: f32,
    pub speed: f32,
    pub movement_speed: f64,
    pub feet_block_top: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MobShape {
    pub width: f32,
    pub eye_height: f32,
    pub step_height: f32,
    pub head_yaw_limit: f32,
}

bitflags::bitflags! {
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct MobStateFlags: u8 {
        const ON_GROUND = 1;
        const IN_LIQUID = 1 << 1;
        const PASSENGER = 1 << 2;
        const FLOATS = 1 << 4;
    }
}
