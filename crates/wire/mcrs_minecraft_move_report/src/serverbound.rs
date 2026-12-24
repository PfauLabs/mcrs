use glam::DVec3;
use mcrs_minecraft_core::Look;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Serverbound {
    Move(Move),
    Accept(Accept),
    VehicleMove(VehicleMove),
    ClientTickEnd,
    PlayerInput,
    PlayerLoaded,
    Pong(i32),
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Move {
    pub position: Option<DVec3>,
    pub look: Option<Look>,
    pub on_ground: bool,
    pub horizontal_collision: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Accept {
    pub teleport_id: i32,
    pub position: DVec3,
    pub look: Look,
}

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct VehicleMove {
    pub position: DVec3,
    pub look: Look,
    pub on_ground: bool,
}
