use core::num::NonZeroI64;

use bevy_ecs::entity::Entity;
use glam::DVec3;
use mcrs_minecraft_loot::registry_keys::LootTable;
use mcrs_minecraft_loot_condition::LootContext;
use mcrs_minecraft_loot_table::LootSource;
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
    Seeded(NonZeroI64),
}
