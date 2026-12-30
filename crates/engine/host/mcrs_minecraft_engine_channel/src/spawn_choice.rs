use bevy_ecs::message::Message;
use mcrs_voxel::{BlockPos, ColumnPos};

#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChooseSpawn {
    pub column: ColumnPos,
    pub height: i32,
    pub fallback: BlockPos,
}

#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpawnChosen {
    pub pos: BlockPos,
}
