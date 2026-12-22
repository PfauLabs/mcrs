use bevy_ecs::entity::Entity;
use bevy_ecs::message::Message;
use bevy_ecs::resource::Resource;
use bevy_ecs::schedule::SystemSet;
use mcrs_minecraft_block::block_schema::PropertySet;
use mcrs_minecraft_block_behaviour::{
    PlaceRequest, WriteId, WriteIdRange, WriteIdSequence, WriteKind, WriteResult,
};
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_random_tick::BlockUpdateFlags;
use mcrs_voxel::SectionPos;
use mcrs_voxel::{BlockPos, BlockStateId};

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub enum VoxelUpdateSet {
    NetworkSync,
}

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WriteAnswerSet {
    Fill,
    Placement,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RequestKind {
    Write(WriteKind),
    FollowUp { writes: WriteIdRange },
}

#[derive(Message)]
pub struct BlockSetRequest {
    pub id: Option<WriteId>,
    pub kind: RequestKind,
    pub dimension: Entity,
    pub pos: BlockPos,
    pub new_state: BlockStateId,
    pub flags: BlockUpdateFlags,
    pub recursion_left: i16,
}

impl BlockSetRequest {
    pub const RECURSION_LIMIT: i16 = 512;

    pub fn set(dimension: Entity, pos: impl Into<BlockPos>, new_state: BlockStateId) -> Self {
        Self {
            id: None,
            kind: RequestKind::Write(WriteKind::Set),
            dimension,
            pos: pos.into(),
            new_state,
            flags: BlockUpdateFlags::ALL,
            recursion_left: Self::RECURSION_LIMIT,
        }
    }

    pub fn replace_keeping_shape(
        dimension: Entity,
        pos: impl Into<BlockPos>,
        expected: BlockStateId,
        new_state: BlockStateId,
    ) -> Self {
        Self {
            kind: RequestKind::Write(WriteKind::Replace { expected }),
            flags: BlockUpdateFlags::CLIENTS | BlockUpdateFlags::KNOWN_SHAPE,
            ..Self::set(dimension, pos, new_state)
        }
    }

    pub fn follow_up(dimension: Entity, anchor: impl Into<BlockPos>, writes: WriteIdRange) -> Self {
        Self {
            kind: RequestKind::FollowUp { writes },
            ..Self::set(dimension, anchor, BlockStateId::AIR)
        }
    }

    pub fn adapt(
        dimension: Entity,
        pos: impl Into<BlockPos>,
        new_state: BlockStateId,
        listed: PropertySet,
    ) -> Self {
        Self {
            kind: RequestKind::Write(WriteKind::Adapt { listed }),
            ..Self::set(dimension, pos, new_state)
        }
    }
}

#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct BlockPlaceRequest {
    pub id: WriteId,
    pub dimension: Entity,
    pub request: PlaceRequest,
    pub placer: EntityUuid,
    pub bounds: Aabb,
    pub recursion_left: i16,
}

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WriteIds(WriteIdSequence);

impl WriteIds {
    pub fn allocate(&mut self) -> WriteId {
        self.0.allocate()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlockChange {
    pub pos: BlockPos,
    pub state: BlockStateId,
}

#[derive(Message, Clone, Copy)]
pub struct BlockPlaced {
    pub chunk: Entity,
    pub chunk_pos: SectionPos,
    pub block_pos: BlockPos,
    pub old_state: BlockStateId,
    pub new_state: BlockStateId,
    pub flags: BlockUpdateFlags,
}

#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlockWriteOutcome {
    pub dimension: Entity,
    pub id: WriteId,
    pub pos: BlockPos,
    pub result: WriteResult,
}
