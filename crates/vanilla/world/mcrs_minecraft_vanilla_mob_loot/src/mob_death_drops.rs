use alloc::vec::Vec;

use bevy_ecs::entity::Entity;
use bevy_ecs::event::EntityEvent;
use glam::DVec3;
use mcrs_minecraft_damage::DamageSource;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_item_stack::ItemStack;

#[derive(EntityEvent, Debug)]
pub struct MobDeathDrops {
    #[event_target]
    pub mob: Entity,
    pub uuid: EntityUuid,
    pub entity_type: EntityType,
    pub position: DVec3,
    pub source: DamageSource,
    pub stacks: Vec<ItemStack>,
    pub cancelled: bool,
}
