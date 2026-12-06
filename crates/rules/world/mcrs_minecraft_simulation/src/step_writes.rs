use crate::BlockUpdateFlags;
use mcrs_voxel::{BlockPos, BlockStateId};

pub trait StepWrites {
    fn set(
        &mut self,
        pos: BlockPos,
        state: BlockStateId,
        flags: BlockUpdateFlags,
        limit: u16,
    ) -> bool;
}
