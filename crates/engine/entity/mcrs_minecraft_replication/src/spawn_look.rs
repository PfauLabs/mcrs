use mcrs_minecraft_item_stack_wire::WireStack;
use mcrs_minecraft_protocol_field::entity::MobLooks;
use mcrs_voxel::{BlockPos, BlockStateId};

#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum SpawnLook {
    Mob(MobLooks),
    Item(WireStack),
    FallingBlock {
        state: BlockStateId,
        start: BlockPos,
    },
    Custom {
        data: i32,
    },
}
