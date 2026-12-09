use crate::voxel_update::BlockSetRequest;
use bevy_ecs::entity::Entity;
use mcrs_minecraft_random_tick::BlockUpdateFlags;
use mcrs_voxel::{BlockPos, BlockStateId};

pub fn remove_block<P: Into<BlockPos>>(dimension: Entity, pos: P) -> BlockSetRequest {
    BlockSetRequest {
        dimension,
        pos: pos.into(),
        new_state: BlockStateId::AIR,
        flags: BlockUpdateFlags::ALL,
        recursion_left: 512,
    }
}
