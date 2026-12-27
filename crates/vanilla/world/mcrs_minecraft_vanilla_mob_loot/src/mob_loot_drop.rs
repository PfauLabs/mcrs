use alloc::vec::Vec;

use bevy_ecs::entity::Entity;
use bevy_ecs::event::Event;
use glam::DVec3;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_item_stack::ItemStack;

#[derive(Event, Debug)]
pub struct MobLootDrop {
    pub mob: Entity,
    pub uuid: EntityUuid,
    pub entity_type: EntityType,
    pub position: DVec3,
    pub stacks: Vec<ItemStack>,
    pub cancelled: bool,
}
