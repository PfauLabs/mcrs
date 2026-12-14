use crate::movement::Movement;
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_scheduled_tick::Kinds;
use mcrs_voxel::{BlockPos, BlockStateId};

pub trait StepUpdates<K: Kinds> {
    fn update_neighbours(&mut self, pos: BlockPos, source: K::Block, skip: Option<Direction>);

    fn update_neighbour(&mut self, target: BlockPos, source: K::Block);

    fn update_neighbour_with_state(
        &mut self,
        target: BlockPos,
        state: BlockStateId,
        source: K::Block,
        movement: Movement,
    );
}
