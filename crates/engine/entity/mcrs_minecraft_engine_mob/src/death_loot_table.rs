use core::num::NonZeroI64;

use bevy_ecs::component::Component;
use mcrs_minecraft_loot::registry_keys::LootTable;
use mcrs_minecraft_resource_id::Id;

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DeathLootTable {
    pub table: DeathTable,
    pub seed: Option<NonZeroI64>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DeathTable {
    #[default]
    OfKind,
    Table(Id<LootTable>),
    Nothing,
}
