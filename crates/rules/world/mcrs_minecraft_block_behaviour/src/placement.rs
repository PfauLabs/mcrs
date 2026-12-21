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
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WriteKind {
    Set,
    Adapt { listed: PropertySet },
    FollowUp { range: WriteIdRange },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct WriteId(u32);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WriteIdSequence(u32);

impl WriteIdSequence {
    pub const fn starting_at(first: u32) -> Self {
        Self(first)
    }

    pub fn allocate(&mut self) -> WriteId {
        let id = WriteId(self.0);
        self.0 = self.0.wrapping_add(1);
        id
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WriteIdRange {
    first: WriteId,
    len: u32,
}

impl WriteIdRange {
    pub const fn new(first: WriteId, len: u32) -> Self {
        Self { first, len }
    }

    pub const fn contains(&self, id: WriteId) -> bool {
        id.0.wrapping_sub(self.first.0) < self.len
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WriteResult {
    Written { state: BlockStateId, changed: bool },
    Updated { positions: u32 },
    Refused(WriteRefusal),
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
