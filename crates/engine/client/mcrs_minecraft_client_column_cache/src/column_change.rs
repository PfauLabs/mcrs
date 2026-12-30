use std::sync::Arc;

use bevy::ecs::message::Message;
use mcrs_minecraft_engine_block_update::ChangedBlocks;
use mcrs_voxel::{BlockPos, BlockStateId, ColumnPos, SectionPos};

use mcrs_minecraft_client_column::Column;

#[derive(Message, Clone)]
pub enum ColumnChange {
    Arrived(ColumnPos, Arc<Column>),
    Departed(ColumnPos, Arc<Column>),
    Rebiomed(ColumnPos),
    Relit(ColumnPos, Vec<i32>),
    Filled(SectionPos),
    Reblocked(BlockPos, BlockStateId),
    Signed(BlockPos),
}

impl ChangedBlocks for ColumnChange {
    fn bounds(&self) -> Option<(BlockPos, BlockPos)> {
        match self {
            Self::Reblocked(at, _) => Some((*at, *at)),
            Self::Arrived(pos, column) | Self::Departed(pos, column) => {
                let mut sections = column.sections().map(|(sy, _)| sy);
                let lowest = sections.next()?;
                let highest = sections.last().unwrap_or(lowest);
                let low = pos.min_block(lowest * 16);
                let high = BlockPos::new(low.x + 15, highest * 16 + 15, low.z + 15);
                Some((low, high))
            }
            Self::Rebiomed(_) | Self::Relit(..) | Self::Filled(_) | Self::Signed(_) => None,
        }
    }
}
