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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Branch {
    pub attachment: FoliageAttachment,
    pub base: i32,
}

#[derive(Debug, Clone, Copy)]
struct SetEntry {
    hash: u32,
    rank: usize,
    pos: BlockPos,
}

#[derive(Debug, Default)]
pub struct SetOrder {
    seen: FxHashSet<BlockPos>,
    entries: Vec<SetEntry>,
}

impl SetOrder {
    pub fn java_order(&mut self, positions: &[BlockPos], out: &mut Vec<BlockPos>) {
        self.sort_java(positions);
        out.clear();
        out.extend(self.entries.iter().map(|entry| entry.pos));
    }

    pub fn height_order(&mut self, positions: &[BlockPos], out: &mut Vec<BlockPos>) {
        self.sort_java(positions);
        for (rank, entry) in self.entries.iter_mut().enumerate() {
            entry.rank = rank;
        }
        self.entries
            .sort_unstable_by_key(|entry| (entry.pos.y, entry.rank));
        out.clear();
        out.extend(self.entries.iter().map(|entry| entry.pos));
    }

    fn sort_java(&mut self, positions: &[BlockPos]) {
        let SetOrder { seen, entries } = self;
        seen.clear();
        entries.clear();
        for &pos in positions {
            if !seen.insert(pos) {
                continue;
            }
            let hash = pos
                .y
                .wrapping_add(pos.z.wrapping_mul(31))
                .wrapping_mul(31)
                .wrapping_add(pos.x) as u32;
            let rank = entries.len();
            entries.push(SetEntry {
                hash: hash ^ (hash >> 16),
                rank,
                pos,
            });
        }
        let mut capacity = 16usize;
        while entries.len() > capacity * 3 / 4 {
            capacity *= 2;
        }
        entries.sort_unstable_by_key(|entry| (entry.hash as usize & (capacity - 1), entry.rank));
    }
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
    pub branches: Vec<Branch>,
    pub leaf_marks: FixedBitSet,
    pub leaf_queues: [Vec<BlockPos>; MAX_LEAF_DISTANCE],
    pub decorator: DecoratorBuffers,
}
