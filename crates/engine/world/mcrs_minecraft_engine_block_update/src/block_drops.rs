use bevy_ecs::entity::Entity;
use bevy_ecs::event::Event;
use bevy_ecs::message::Message;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_voxel::{BlockPos, BlockStateId};

pub trait BlockDrops {
    type Loot: Send + Sync + 'static;

    fn drops(
        &self,
        _loot: &Self::Loot,
        _block: &DroppingBlock,
        _block_at: impl Fn(BlockPos) -> Option<BlockStateId>,
        _drops: &mut Vec<ItemStack>,
    ) {
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct NoBlockLoot;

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
pub struct ItemDropped {
    pub at: BlockPos,
    pub stack: ItemStack,
}

#[derive(Event, Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlockBroken {
    pub at: BlockPos,
    pub state: BlockStateId,
    pub left: BlockStateId,
    pub other: Option<(BlockPos, BlockStateId)>,
    pub drops: bool,
    pub harvests: bool,
    pub breaker: Entity,
}
