use mcrs_minecraft_wire::Decode;
use mcrs_minecraft_wire::Encode;
use mcrs_minecraft_wire::VarInt;
use mcrs_voxel::BlockPos;

use crate::PathTypeId;

#[derive(Clone, Debug, PartialEq, Encode, Decode)]
pub struct DebugPath {
    pub route: PathRoute,
    pub countdown: VarInt,
}

#[derive(Clone, Debug, PartialEq, Encode, Decode)]
pub struct PathRoute {
    pub reached: bool,
    pub next: i32,
    pub target: BlockPos,
    pub nodes: Vec<PathNode>,
    pub open: Vec<PathNode>,
    pub closed: Vec<PathNode>,
    pub targets: Vec<PathNode>,
    pub waypoint_distance: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Encode, Decode)]
pub struct PathNode {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub walked: f32,
    pub malus: f32,
    pub closed: bool,
    pub kind: PathTypeId,
    pub total_cost: f32,
}

impl PathNode {
    #[must_use]
    pub fn target(at: BlockPos) -> Self {
        Self {
            x: at.x,
            y: at.y,
            z: at.z,
            ..Self::default()
        }
    }
}
