use bevy_ecs::message::Message;
use glam::DVec3;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_item_entity::ItemEntity;
use mcrs_minecraft_item_stack::ItemStack;

#[derive(Message, Clone, Debug)]
pub struct ItemSpawnRequest {
    pub stack: ItemStack,
    pub position: DVec3,
    pub key: EntityUuid,
    pub values: ItemEntity,
    pub owner: Option<u128>,
    pub thrower: Option<u128>,
}
