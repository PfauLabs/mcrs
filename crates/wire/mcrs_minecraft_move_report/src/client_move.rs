use glam::DVec3;

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Move {
    pub position: Option<DVec3>,
    pub on_ground: bool,
    pub horizontal_collision: bool,
}
