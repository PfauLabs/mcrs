use crate::BlockUpdateFlags;
use crate::scalar::GameTick;
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_volume::{Kinds, TickUrgency, Unavailable};
use mcrs_voxel::{BlockPos, BlockStateId};

pub trait StepWorld<K: Kinds> {
    fn now(&self) -> GameTick;

    fn state(&mut self, pos: BlockPos) -> Result<BlockStateId, Unavailable>;

    fn set(
        &mut self,
        pos: BlockPos,
        state: BlockStateId,
        flags: BlockUpdateFlags,
        limit: u16,
    ) -> bool;

    fn schedule_block_tick(
        &mut self,
        pos: BlockPos,
        block: K::Block,
        delay: i32,
        priority: TickUrgency,
    );

    fn schedule_fluid_tick(
        &mut self,
        pos: BlockPos,
        fluid: K::Fluid,
        delay: i32,
        priority: TickUrgency,
    );

    fn queue_block_event(&mut self, pos: BlockPos, block: K::Block, a: i32, b: i32);

    fn has_scheduled_block_tick(&mut self, pos: BlockPos, block: K::Block) -> bool;

    fn will_tick_this_tick(&self, pos: BlockPos, block: K::Block) -> bool;

    fn update_neighbours(&mut self, pos: BlockPos, source: K::Block, skip: Option<Direction>);

    fn update_neighbour(&mut self, target: BlockPos, source: K::Block);

    fn update_neighbour_with_state(
        &mut self,
        target: BlockPos,
        state: BlockStateId,
        source: K::Block,
        moved_by_piston: bool,
    );
}
