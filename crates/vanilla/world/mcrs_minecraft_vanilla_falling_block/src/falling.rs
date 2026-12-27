use bevy_ecs::component::Component;
use mcrs_minecraft_falling_block::{Fall, Landing, Start, TargetCell};
use mcrs_voxel::BlockStateId;

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Falling(pub Fall);

#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct PendingFall {
    pub start: Start,
    pub expected: BlockStateId,
}

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Landed {
    pub landing: Landing,
    pub cell: TargetCell,
}
