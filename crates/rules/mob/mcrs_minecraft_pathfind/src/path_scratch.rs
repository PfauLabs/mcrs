use mcrs_minecraft_collision_shape::PathType;
use mcrs_voxel::BlockPos;
use rustc_hash::FxHashMap;

#[derive(Default)]
pub struct PathScratch {
    pub(crate) block_types: FxHashMap<BlockPos, PathType>,
    pub(crate) mob_types: FxHashMap<BlockPos, PathType>,
    pub(crate) safe_columns: FxHashMap<BlockPos, bool>,
}

impl PathScratch {
    pub fn clear(&mut self) {
        self.block_types.clear();
        self.mob_types.clear();
        self.safe_columns.clear();
    }
}
