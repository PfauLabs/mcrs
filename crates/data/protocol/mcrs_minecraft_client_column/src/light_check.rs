use mcrs_voxel::{BlockPos, BlockStateId};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LightCheck {
    pub pos: BlockPos,
    pub old: BlockStateId,
    pub new: BlockStateId,
}
