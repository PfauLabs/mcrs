use bevy_ecs::message::Message;
use glam::DVec3;
use mcrs_minecraft_entity_kind::{HeadLimits, has_kind};
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_motion_state::Rotation;
use mcrs_minecraft_motion_state::Velocity;
use mcrs_minecraft_protocol_field::entity::MobLooks;

use crate::death_loot_table::DeathLootTable;

#[derive(Message, Clone, Debug, PartialEq)]
pub struct MobSpawnRequest {
    pub entity_type: EntityType,
    pub position: DVec3,
    pub rotation: Rotation,
    pub velocity: Velocity,
    pub uuid: u128,
    pub setup: SpawnSetup,
    pub extras: MobExtras,
}

impl MobSpawnRequest {
    #[must_use]
    pub const fn accepts(entity_type: EntityType) -> bool {
        has_kind(entity_type) && HeadLimits::of(entity_type).is_some()
    }

    #[must_use]
    pub fn new(entity_type: EntityType, position: DVec3, uuid: u128) -> Self {
        Self {
            entity_type,
            position,
            rotation: Rotation::default(),
            velocity: Velocity::default(),
            uuid,
            setup: SpawnSetup::None,
            extras: MobExtras::default(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MobExtras {
    pub no_ai: bool,
    pub on_ground: bool,
    pub custom_name: Option<String>,
    pub tags: Vec<String>,
    pub death_loot: DeathLootTable,
    pub looks: MobLooks,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SpawnSetup {
    First,
    None,
}
