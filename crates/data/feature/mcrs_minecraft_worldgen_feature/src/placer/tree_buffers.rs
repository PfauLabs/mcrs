use fixedbitset::FixedBitSet;
use mcrs_voxel::BlockPos;
use rustc_hash::FxHashSet;

pub const MAX_LEAF_DISTANCE: usize = 7;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrunkFootprint {
    Single,
    Double,
}

impl TrunkFootprint {
    pub const fn offset(self) -> i32 {
        match self {
            TrunkFootprint::Single => 0,
            TrunkFootprint::Double => 1,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FoliageAttachment {
    pub pos: BlockPos,
    pub radius_offset_xz: i32,
    pub trunk_width: TrunkFootprint,
}

impl FoliageAttachment {
    pub const fn new(pos: BlockPos, radius_offset_xz: i32, trunk_width: TrunkFootprint) -> Self {
        FoliageAttachment {
            pos,
            radius_offset_xz,
            trunk_width,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct SetEntry {
    pub hash: u32,
    pub rank: usize,
    pub pos: BlockPos,
}

#[derive(Debug, Default)]
pub struct SetOrder {
    pub seen: FxHashSet<BlockPos>,
    pub entries: Vec<SetEntry>,
}

#[derive(Debug, Default)]
pub struct DecoratorBuffers {
    pub logs: Vec<BlockPos>,
    pub leaves: Vec<BlockPos>,
    pub roots: Vec<BlockPos>,
    pub decorations: Vec<BlockPos>,
    pub ground: Vec<BlockPos>,
    pub picked: Vec<BlockPos>,
    pub excluded: FxHashSet<BlockPos>,
    pub order: SetOrder,
}

#[derive(Debug, Default)]
pub struct TreeBuffers {
    pub logs: Vec<BlockPos>,
    pub leaves: Vec<BlockPos>,
    pub leaf_set: FxHashSet<BlockPos>,
    pub roots: Vec<BlockPos>,
    pub root_path: Vec<BlockPos>,
    pub attachments: Vec<FoliageAttachment>,
    pub branch_bases: Vec<i32>,
    pub leaf_marks: FixedBitSet,
    pub leaf_queues: [Vec<BlockPos>; MAX_LEAF_DISTANCE],
    pub decorator: DecoratorBuffers,
}
