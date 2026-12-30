use alloc::string::String;
use core::fmt::Write;
use core::num::NonZeroI64;

use bevy_ecs::component::Component;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_loot::registry_keys::LootTable;
use mcrs_minecraft_registries::Entries;
use mcrs_minecraft_resource::ResourceLocation;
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

pub(crate) fn death_loot_table(
    tables: &Entries<'_, LootTable>,
    entity_type: EntityType,
    chosen: DeathLootTable,
    name: &mut String,
) -> Option<Id<LootTable>> {
    match chosen.table {
        DeathTable::Table(table) => return Some(table),
        DeathTable::Nothing => return None,
        DeathTable::OfKind => {}
    }
    let kind = entity_type.location();
    name.clear();
    write!(name, "{}:entities/{}", kind.namespace(), kind.path()).ok()?;
    let location = ResourceLocation::parse(name)?;
    let table = tables.by_name(location);
    if table.is_none() {
        tracing::warn!("a mob drops nothing: there is no loot table {location}");
    }
    table
}
