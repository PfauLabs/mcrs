use bevy_ecs::entity::Entity;
use bevy_ecs::event::EntityEvent;
use glam::DVec3;
use mcrs_minecraft_vanilla_item_launch::DropStacks;
use mcrs_voxel::BlockStateId;

#[derive(EntityEvent, Debug)]
pub struct FallingBlockDrops {
    pub entity: Entity,
    pub state: BlockStateId,
    pub position: DVec3,
    pub stacks: DropStacks,
}
