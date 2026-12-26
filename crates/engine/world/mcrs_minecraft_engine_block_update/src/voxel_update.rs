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

#[derive(Message)]
pub struct BlockSetRequest {
    pub dimension: Entity,
    pub pos: BlockPos,
    pub new_state: BlockStateId,
    pub flags: BlockUpdateFlags,
    pub recursion_left: i16,
}

impl BlockSetRequest {
    pub const RECURSION_LIMIT: i16 = 512;

    pub fn set(dimension: Entity, pos: impl Into<BlockPos>, new_state: BlockStateId) -> Self {
        Self {
            dimension,
            pos: pos.into(),
            new_state,
            flags: BlockUpdateFlags::ALL,
            recursion_left: Self::RECURSION_LIMIT,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlockChange {
    pub pos: BlockPos,
    pub state: BlockStateId,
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
