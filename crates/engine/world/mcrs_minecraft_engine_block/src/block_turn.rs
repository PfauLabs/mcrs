use std::collections::VecDeque;

use bevy_ecs::entity::Entity;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::{In, RegisteredSystemError, SystemId};
use bevy_ecs::world::World;
use mcrs_minecraft_block_behaviour::WriteRefusal;
use mcrs_minecraft_engine_block_update::BlockBroken;
use mcrs_minecraft_simulation::{CellWrite, PlaceWrite};
use mcrs_voxel::BlockPos;
use mcrs_voxel::BlockStateId;
use smallvec::SmallVec;

#[derive(Clone, Debug, PartialEq)]
pub enum BlockTurn {
    Break(BlockBreak),
    Place(PlaceWrite),
    Write(SmallVec<[CellWrite; 2]>),
}

impl BlockTurn {
    #[must_use]
    pub fn set(pos: BlockPos, state: BlockStateId) -> Self {
        Self::Write(SmallVec::from_iter([CellWrite::set(pos, state)]))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlockBreak {
    pub pos: BlockPos,
    pub breaker: Option<Entity>,
    pub drops: bool,
    pub expected: Option<BlockStateId>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TurnReport {
    pub changed: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum TurnError {
    #[error("the block turn did not run: {0}")]
    NotRun(NotRun),
    #[error("the world refused the block turn: {0:?}")]
    Refused(WriteRefusal),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum NotRun {
    #[error("the world has no block simulation")]
    NoSimulation,
    #[error("the block definitions or the block rules are not installed")]
    RulesNotReady,
    #[error("the world has no dimension with a layout")]
    NoDimension,
    #[error("the player left the dimension")]
    PlayerLeft,
    #[error("the system of the block turn failed")]
    SystemFailed,
}

pub type TurnResult = Result<TurnReport, TurnError>;

#[derive(Resource, Clone, Copy)]
pub(crate) struct TurnRunner(pub(crate) SystemId<In<BlockTurn>, TurnResult>);

pub(crate) fn run_turn(world: &mut World, turn: BlockTurn) -> TurnResult {
    let Some(&TurnRunner(system)) = world.get_resource() else {
        return Err(TurnError::NotRun(NotRun::NoSimulation));
    };
    let result = world
        .run_system_with(system, turn)
        .unwrap_or_else(|error| Err(TurnError::NotRun(not_run(&error))));
    announce_broken_blocks(world);
    result
}

fn not_run(error: &RegisteredSystemError<In<BlockTurn>, TurnResult>) -> NotRun {
    match error {
        RegisteredSystemError::Skipped(_) => NotRun::RulesNotReady,
        RegisteredSystemError::Failed(_) => {
            tracing::error!("{error}");
            NotRun::SystemFailed
        }
        _ => NotRun::SystemFailed,
    }
}

#[derive(Resource, Default)]
pub(crate) struct BrokenBlocks {
    pending: VecDeque<BlockBroken>,
    announcing: bool,
}

impl BrokenBlocks {
    pub(crate) fn push(&mut self, broken: BlockBroken) {
        self.pending.push_back(broken);
    }
}

fn announce_broken_blocks(world: &mut World) {
    let first = world
        .get_resource_mut::<BrokenBlocks>()
        .is_some_and(|mut broken| !core::mem::replace(&mut broken.announcing, true));
    if !first {
        return;
    }
    while let Some(mut broken) = world.get_resource_mut::<BrokenBlocks>() {
        let Some(mut next) = broken.pending.pop_front() else {
            broken.announcing = false;
            return;
        };
        world.trigger_ref(&mut next);
        world.flush();
        world.write_message_batch(next.drops);
    }
}
