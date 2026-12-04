use mcrs_voxel::BlockPos;

use crate::kinds::Kinds;
use crate::tick_priority::TickPriority;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PendingTick<K: Kinds> {
    Block {
        pos: BlockPos,
        block: K::Block,
        delay: i32,
        priority: TickPriority,
    },
    Fluid {
        pos: BlockPos,
        fluid: K::Fluid,
        delay: i32,
        priority: TickPriority,
    },
}

impl<K: Kinds> PendingTick<K> {
    pub fn pos(&self) -> BlockPos {
        match self {
            Self::Block { pos, .. } | Self::Fluid { pos, .. } => *pos,
        }
    }
}
