use alloc::string::String;
use core::fmt::Write;

use mcrs_minecraft_engine_mob::{DeathLootTable, DeathTable};
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_loot::registry_keys::LootTable;
use mcrs_minecraft_registries::Entries;
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_resource_id::Id;

pub(crate) fn death_loot_table(
    tables: &Entries<'_, LootTable>,
    entity_type: EntityType,
    chosen: Option<&DeathLootTable>,
    name: &mut String,
) -> Option<Id<LootTable>> {
    match chosen.map(|chosen| chosen.table).unwrap_or_default() {
        DeathTable::Table(table) => return Some(table),
        DeathTable::Unknown => return None,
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
