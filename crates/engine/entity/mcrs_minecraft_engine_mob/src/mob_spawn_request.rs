use bevy_ecs::message::Message;
use glam::DVec3;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;

use crate::death_loot_table::DeathLootTable;

#[derive(Message, Clone, Debug, PartialEq)]
pub struct MobSpawnRequest {
    pub entity_type: EntityType,
    pub position: DVec3,
    pub uuid: u128,
    pub setup: SpawnSetup,
    pub extras: MobExtras,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MobExtras {
    pub no_ai: bool,
    pub on_ground: bool,
    pub custom_name: Option<String>,
    pub tags: Vec<String>,
    pub death_loot: Option<DeathLootTable>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SpawnSetup {
    First,
    None,
}
