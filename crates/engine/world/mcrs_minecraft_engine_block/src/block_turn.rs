use bevy_ecs::entity::Entity;
use bevy_ecs::resource::Resource;
use bevy_ecs::world::World;
use mcrs_minecraft_block_behaviour::WriteKind;
use mcrs_minecraft_block_behaviour::WriteRefusal;
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_random_tick::BlockUpdateFlags;
use mcrs_minecraft_simulation::PlaceWrite;
use mcrs_voxel::BlockPos;
use mcrs_voxel::BlockStateId;

#[derive(Clone, Debug, PartialEq)]
pub enum BlockTurn {
    Break(BlockBreak),
    Place(PlaceWrite),
    Write(Vec<CellWrite>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlockBreak {
    pub pos: BlockPos,
    pub state: BlockStateId,
    pub breaker: PlayerSession,
    pub player: Entity,
    pub drops: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CellWrite {
    pub pos: BlockPos,
    pub state: BlockStateId,
    pub kind: WriteKind,
    pub flags: BlockUpdateFlags,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TurnReport {
    pub changed: u32,
    pub refusal: Option<WriteRefusal>,
}

#[derive(Resource, Clone, Copy)]
pub(crate) struct TurnRunner(pub(crate) fn(&mut World, BlockTurn) -> TurnReport);

pub(crate) fn run_turn(world: &mut World, turn: BlockTurn) -> TurnReport {
    let Some(&TurnRunner(run)) = world.get_resource() else {
        tracing::warn!("a block turn reached a world without a block simulation; dropping");
        return TurnReport::default();
    };
    run(world, turn)
}
