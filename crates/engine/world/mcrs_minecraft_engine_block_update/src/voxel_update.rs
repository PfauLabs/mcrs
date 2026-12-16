use bevy_ecs::entity::Entity;
use bevy_ecs::message::{Message, MessageWriter};
use bevy_ecs::schedule::SystemSet;
use mcrs_minecraft_engine_section::WorldViewMut;
use mcrs_minecraft_random_tick::BlockUpdateFlags;
use mcrs_minecraft_volume::BlockVolumeMut;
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
pub struct CellBlockWrite {
    pub pos: BlockPos,
    pub new_state: BlockStateId,
    pub flags: BlockUpdateFlags,
    pub recursion_left: i16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlockChange {
    pub pos: BlockPos,
    pub state: BlockStateId,
}

pub fn apply_write(
    blocks: &mut WorldViewMut,
    writer: &mut MessageWriter<BlockPlaced>,
    dimension: Entity,
    write: CellBlockWrite,
) {
    let Some(mut view) = blocks.get_mut(dimension) else {
        tracing::warn!(
            target: "voxel_update",
            ?dimension,
            pos = ?write.pos,
            "a block write names no dimension; dropping",
        );
        return;
    };
    let chunk_pos = SectionPos::from(write.pos);
    let old_state = match view.set_block(write.pos, write.new_state) {
        Ok(old_state) => old_state,
        Err(why) => {
            if view.section_entity(chunk_pos).is_none() {
                tracing::trace!(
                    target: "voxel_update",
                    %why,
                    pos = ?write.pos,
                    "a block write found no section; dropping",
                );
            }
            return;
        }
    };
    if old_state == write.new_state {
        return;
    }
    let Some(chunk) = view.section_entity(chunk_pos) else {
        return;
    };
    writer.write(BlockPlaced {
        chunk,
        chunk_pos,
        block_pos: write.pos,
        old_state,
        new_state: write.new_state,
        flags: write.flags,
    });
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
