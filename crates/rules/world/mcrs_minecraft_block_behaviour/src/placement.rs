use mcrs_minecraft_block::block_schema::PropertySet;
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_volume::{Denied, Unavailable};
use mcrs_voxel::{BlockPos, BlockStateId};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlaceRequest {
    pub clicked: BlockPos,
    pub face: Direction,
    pub cursor: [f32; 3],
    pub yaw: f32,
    pub pitch: f32,
    pub sneaking: bool,
    pub held: BlockStateId,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placement {
    pub target: BlockPos,
    pub state: BlockStateId,
    pub additional: Option<PlacedCell>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlacedCell {
    pub pos: BlockPos,
    pub state: BlockStateId,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OtherPart {
    pub pos: BlockPos,
    pub state: BlockStateId,
    pub hit_is_main: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WriteKind {
    Set,
    Adapt { listed: PropertySet },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WriteRefusal {
    Unloaded,
    OutsideWorld,
    NotPlaceable,
    Unsupported,
    Obstructed,
    NotWritable,
}

impl From<Unavailable> for WriteRefusal {
    fn from(why: Unavailable) -> Self {
        match why {
            Unavailable::Outside => Self::OutsideWorld,
            Unavailable::Unloaded => Self::Unloaded,
            Unavailable::Foreign => Self::NotWritable,
        }
    }
}

impl From<Denied> for WriteRefusal {
    fn from(why: Denied) -> Self {
        match why {
            Denied::Outside => Self::OutsideWorld,
            Denied::Unloaded => Self::Unloaded,
            Denied::Foreign | Denied::ReadOnly => Self::NotWritable,
        }
    }
}
