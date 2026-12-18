use bevy_ecs::entity::Entity;
use bevy_ecs::message::Message;
use mcrs_voxel::BlockPos;

#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct PickBlockRequest {
    pub player: Entity,
    pub pos: BlockPos,
    pub include_data: bool,
}
