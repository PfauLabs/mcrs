use bevy_ecs::entity::Entity;
use bevy_ecs::event::Event;
use bevy_ecs::message::Message;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_voxel::{BlockPos, BlockStateId};
use smallvec::SmallVec;

pub trait BlockDrops {
    fn drops(
        &self,
        _block: &DroppingBlock,
        _block_at: impl Fn(BlockPos) -> Option<BlockStateId>,
        _drops: &mut Vec<ItemStack>,
    ) {
    }
}

#[derive(Clone, Debug)]
pub struct DroppingBlock {
    pub at: BlockPos,
    pub state: BlockStateId,
    pub tool: Option<ItemStack>,
    pub breaker: Option<Entity>,
    pub tick: u64,
    pub turn: u32,
    pub world_seed: u64,
}

#[derive(Message, Clone, Debug)]
pub struct BlockDropsRolled {
    pub at: BlockPos,
    pub state: BlockStateId,
    pub breaker: Option<Entity>,
    pub stacks: SmallVec<[ItemStack; 1]>,
}

#[derive(Event, Clone, Debug)]
pub struct BlockBroken {
    pub at: BlockPos,
    pub state: BlockStateId,
    pub breaker: Option<Entity>,
}
