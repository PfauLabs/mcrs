use bevy_ecs::message::Message;
use mcrs_voxel::{BlockPos, ColumnPos};

#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChooseSpawn {
    pub column: ColumnPos,
    pub top: SearchTop,
    pub fallback: BlockPos,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchTop {
    Heightmap,
    Height(i32),
}

#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpawnChosen {
    pub pos: BlockPos,
}
