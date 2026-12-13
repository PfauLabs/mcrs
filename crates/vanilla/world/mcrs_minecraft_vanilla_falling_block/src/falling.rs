use bevy_ecs::component::Component;
use mcrs_minecraft_falling_block::{Fall, Landing, Start};
use mcrs_voxel::BlockPos;

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Falling(pub Fall);

#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct PendingFall(pub Start);

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Landed {
    pub landing: Landing,
    pub target: BlockPos,
}
