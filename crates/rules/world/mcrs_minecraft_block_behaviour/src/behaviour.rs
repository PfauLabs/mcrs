use crate::movement::Movement;
use crate::placement::{OtherPart, PlaceRequest, Placement, WriteRefusal};
use crate::step_blocks::StepBlocks;
use crate::step_schedule::StepSchedule;
use crate::step_updates::StepUpdates;
use crate::step_writes::StepWrites;
use mcrs_minecraft_block::block_schema::PropertySet;
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_random::legacy::LegacyRandom;
use mcrs_minecraft_random_tick::{Footprints, RandomTicks};
use mcrs_minecraft_scheduled_tick::Kinds;
use mcrs_minecraft_volume::Unavailable;
use mcrs_minecraft_voxel_shape::Aabb;
use mcrs_voxel::{BlockPos, BlockStateId};

pub trait BlockFacts<K: Kinds> {
    fn block_of(&self, state: BlockStateId) -> K::Block;

    fn fluid_of(&self, state: BlockStateId) -> Option<K::Fluid>;

    fn void_air(&self) -> BlockStateId;

    fn is_air(&self, state: BlockStateId) -> bool;

    fn is_rail(&self, state: BlockStateId) -> bool;

    fn is_redstone_wire(&self, state: BlockStateId) -> bool;

    fn wire_connects(&self, state: BlockStateId, direction: Direction) -> bool;

    fn is_comparator(&self, state: BlockStateId) -> bool;

    fn is_redstone_conductor(&self, state: BlockStateId) -> bool;

    fn has_analog_output(&self, state: BlockStateId) -> bool;

    fn legacy_block_of_fluid(&self, state: BlockStateId) -> BlockStateId;

    fn collision_boxes(&self, _state: BlockStateId) -> &[Aabb] {
        &[]
    }
}

pub trait BlockBehaviour<K: Kinds>: Sync + Sized {
    fn block_tick<W: StepBlocks + StepWrites + StepSchedule<K> + StepUpdates<K>>(
        &self,
        _world: &mut W,
        _at: BlockPos,
        _state: BlockStateId,
    ) {
    }

    fn fluid_tick<W: StepBlocks + StepWrites + StepSchedule<K> + StepUpdates<K>>(
        &self,
        _world: &mut W,
        _at: BlockPos,
        _state: BlockStateId,
        _fluid: K::Fluid,
    ) {
    }

    fn random_ticks(&self, _state: BlockStateId) -> RandomTicks {
        RandomTicks::empty()
    }

    fn reach(&self, _state: BlockStateId) -> u8 {
        Footprints::DEFAULT
    }

    fn random_tick<W: StepBlocks + StepWrites + StepSchedule<K> + StepUpdates<K>>(
        &self,
        _world: &mut W,
        _at: BlockPos,
        _state: BlockStateId,
        _random: &mut LegacyRandom,
    ) {
    }

    fn fluid_random_tick<W: StepBlocks + StepWrites + StepSchedule<K> + StepUpdates<K>>(
        &self,
        _world: &mut W,
        _at: BlockPos,
        _state: BlockStateId,
        _fluid: K::Fluid,
        _random: &mut LegacyRandom,
    ) {
    }

    fn precipitation<W: StepBlocks + StepWrites + StepSchedule<K> + StepUpdates<K>>(
        &self,
        _world: &mut W,
        _x: i32,
        _z: i32,
        _random: &mut LegacyRandom,
    ) {
    }

    fn block_event<W: StepBlocks + StepWrites + StepSchedule<K> + StepUpdates<K>>(
        &self,
        _world: &mut W,
        _at: BlockPos,
        _state: BlockStateId,
        _a: i32,
        _b: i32,
    ) -> bool {
        false
    }

    fn removed<W: StepBlocks + StepWrites + StepSchedule<K> + StepUpdates<K>>(
        &self,
        _world: &mut W,
        _at: BlockPos,
        _old: BlockStateId,
        _moved_by_piston: bool,
    ) {
    }

    fn placed<W: StepBlocks + StepWrites + StepSchedule<K> + StepUpdates<K>>(
        &self,
        _world: &mut W,
        _at: BlockPos,
        _new: BlockStateId,
        _old: BlockStateId,
        _moved_by_piston: bool,
    ) {
    }

    fn neighbour_changed<W: StepBlocks + StepWrites + StepSchedule<K> + StepUpdates<K>>(
        &self,
        _world: &mut W,
        _at: BlockPos,
        _state: BlockStateId,
        _source: K::Block,
        _movement: Movement,
    ) {
    }

    fn place(
        &self,
        _request: &PlaceRequest,
        _read: impl FnMut(BlockPos) -> Result<BlockStateId, Unavailable>,
    ) -> Result<Placement, WriteRefusal> {
        Err(WriteRefusal::NotPlaceable)
    }

    fn other_part(
        &self,
        _at: BlockPos,
        _state: BlockStateId,
        _read: impl FnMut(BlockPos) -> Result<BlockStateId, Unavailable>,
    ) -> Option<OtherPart> {
        None
    }

    fn adapt_state(
        &self,
        state: BlockStateId,
        _at: BlockPos,
        _listed: PropertySet,
        _read: impl FnMut(BlockPos) -> Result<BlockStateId, Unavailable>,
    ) -> Result<BlockStateId, Unavailable> {
        Ok(state)
    }

    fn update_shape<W: StepBlocks + StepSchedule<K>>(
        &self,
        _world: &mut W,
        _at: BlockPos,
        state: BlockStateId,
        _from: Direction,
        _neighbour: BlockPos,
        _neighbour_state: BlockStateId,
    ) -> BlockStateId {
        state
    }
}
