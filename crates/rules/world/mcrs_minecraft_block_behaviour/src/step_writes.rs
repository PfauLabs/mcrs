use mcrs_minecraft_random_tick::BlockUpdateFlags;
use mcrs_voxel::{BlockPos, BlockStateId};

pub trait StepWrites {
    fn set(
        &mut self,
        pos: BlockPos,
        state: BlockStateId,
        flags: BlockUpdateFlags,
        limit: u16,
    ) -> bool;

    fn start_fall(&mut self, pos: BlockPos, state: BlockStateId);
}
