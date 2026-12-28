use bevy_ecs::entity::Entity;
use glam::DVec3;
use mcrs_minecraft_loot::registry_keys::LootTable;
use mcrs_minecraft_loot_condition::LootContext;
use mcrs_minecraft_loot_table::{LootSource, RollError};
use mcrs_minecraft_resource_id::Id;

#[derive(Debug)]
pub struct LootRoll<'a> {
    pub table: Id<LootTable>,
    pub context: LootContext<'a, Entity>,
    pub stream: LootStream,
    pub placed: Option<(Entity, DVec3)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LootStream {
    Keyed(LootSource),
    Seeded(i64),
}

#[derive(Debug)]
pub enum LootRollError {
    NotBaked,
    Roll(RollError),
}

impl core::fmt::Display for LootRollError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::NotBaked => f.write_str("the loot tables are not baked"),
            Self::Roll(error) => error.fmt(f),
        }
    }
}

impl core::error::Error for LootRollError {}

impl From<RollError> for LootRollError {
    fn from(error: RollError) -> Self {
        Self::Roll(error)
    }
}
