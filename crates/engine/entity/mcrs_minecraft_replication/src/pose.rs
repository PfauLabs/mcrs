use glam::DVec3;
use mcrs_minecraft_core::Look;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub position: DVec3,
    pub look: Look,
}
