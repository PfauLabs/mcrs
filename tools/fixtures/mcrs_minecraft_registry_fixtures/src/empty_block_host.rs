use mcrs_minecraft_location_predicate::BlockHost;
use mcrs_voxel::{BlockPos, BlockStateId};

#[must_use]
pub fn empty_block_host() -> BlockHost<fn(BlockPos) -> Option<BlockStateId>> {
    BlockHost::new(|_| None)
}
