use bevy_ecs::entity::Entity;
use bevy_ecs::message::Message;
use bevy_ecs::schedule::SystemSet;
use mcrs_minecraft_random_tick::BlockUpdateFlags;
use mcrs_voxel::SectionPos;
use mcrs_voxel::{BlockPos, BlockStateId};

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub enum VoxelUpdateSet {
    NetworkSync,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlockChange {
    pub pos: BlockPos,
    pub state: BlockStateId,
}

pub trait ChangedBlocks {
    fn bounds(&self) -> Option<(BlockPos, BlockPos)>;
}

#[derive(Message, Clone, Copy)]
pub struct BlockPlaced {
    pub chunk: Entity,
    pub chunk_pos: SectionPos,
    pub block_pos: BlockPos,
    pub old_state: BlockStateId,
    pub new_state: BlockStateId,
    pub flags: BlockUpdateFlags,
}

impl ChangedBlocks for BlockPlaced {
    fn bounds(&self) -> Option<(BlockPos, BlockPos)> {
        Some((self.block_pos, self.block_pos))
    }
}

#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct FallRequest {
    pub pos: BlockPos,
    pub state: BlockStateId,
}
