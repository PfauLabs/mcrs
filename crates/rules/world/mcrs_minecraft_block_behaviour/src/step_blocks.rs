use mcrs_minecraft_volume::Unavailable;
use mcrs_voxel::{BlockPos, BlockStateId};

pub trait StepBlocks {
    fn state(&mut self, pos: BlockPos) -> Result<BlockStateId, Unavailable>;
}
