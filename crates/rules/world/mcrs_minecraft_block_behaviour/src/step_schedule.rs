use mcrs_minecraft_random_tick::GameTick;
use mcrs_minecraft_scheduled_tick::{Kinds, TickUrgency};
use mcrs_voxel::BlockPos;

pub trait StepSchedule<K: Kinds> {
    fn now(&self) -> GameTick;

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

    fn has_scheduled_block_tick(&mut self, _pos: BlockPos, _block: K::Block) -> bool {
        false
    }

    fn will_tick_this_tick(&self, _pos: BlockPos, _block: K::Block) -> bool {
        false
    }
}
