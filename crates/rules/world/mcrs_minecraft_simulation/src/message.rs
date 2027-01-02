use mcrs_minecraft_block_behaviour::{Movement, PlaceRequest, WriteKind};
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_random_tick::{BlockUpdateFlags, GameTick, SubTick};
use mcrs_minecraft_scheduled_tick::{Kinds, TickUrgency};
use mcrs_minecraft_simulation_queue::BlockEvent;
use mcrs_voxel::{BlockPos, BlockStateId, SectionPos};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Message<K: Kinds> {
    pub stamp: SubTick,
    pub body: MessageBody<K>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdateRequest<K: Kinds> {
    Around {
        source: BlockPos,
        block: K::Block,
        skip: Option<Direction>,
    },
    Single {
        target: BlockPos,
        block: K::Block,
    },
    WithState {
        target: BlockPos,
        state: BlockStateId,
        block: K::Block,
        movement: Movement,
    },
    Shape {
        target: BlockPos,
        from: Direction,
        neighbour_state: BlockStateId,
        flags: BlockUpdateFlags,
        limit: u16,
    },
}

impl<K: Kinds> UpdateRequest<K> {
    pub(crate) fn pos(&self) -> BlockPos {
        match self {
            Self::Around { source, .. } => *source,
            Self::Single { target, .. }
            | Self::WithState { target, .. }
            | Self::Shape { target, .. } => *target,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MessageBody<K: Kinds> {
    Set {
        kind: WriteKind,
        pos: BlockPos,
        state: BlockStateId,
        flags: BlockUpdateFlags,
        limit: u16,
    },
    BlockTick {
        pos: BlockPos,
        block: K::Block,
        due: GameTick,
        priority: TickUrgency,
    },
    FluidTick {
        pos: BlockPos,
        fluid: K::Fluid,
        due: GameTick,
        priority: TickUrgency,
    },
    Event(BlockEvent<K::Block>),
    Update(UpdateRequest<K>),
}

impl<K: Kinds> Message<K> {
    pub(crate) fn section(&self) -> SectionPos {
        let pos = match &self.body {
            MessageBody::Set { pos, .. }
            | MessageBody::BlockTick { pos, .. }
            | MessageBody::FluidTick { pos, .. } => *pos,
            MessageBody::Event(event) => event.pos,
            MessageBody::Update(request) => request.pos(),
        };
        SectionPos::from(pos)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CellWrite {
    pub pos: BlockPos,
    pub state: BlockStateId,
    pub kind: WriteKind,
    pub flags: BlockUpdateFlags,
}

impl CellWrite {
    #[must_use]
    pub fn set(pos: BlockPos, state: BlockStateId) -> Self {
        Self {
            pos,
            state,
            kind: WriteKind::Set,
            flags: BlockUpdateFlags::ALL,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlaceWrite {
    pub request: PlaceRequest,
    pub placer: EntityUuid,
    pub bounds: Aabb,
}
