use alloc::string::String;
use core::fmt::Write;

use bevy_ecs::component::Component;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_loot::registry_keys::LootTable;
use mcrs_minecraft_registries::Entries;
use mcrs_minecraft_resource::{ResourceKeyBuf, ResourceLocation};
use mcrs_minecraft_resource_id::Id;

#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub struct DeathLootTable(pub ResourceKeyBuf<LootTable>);

pub(crate) fn death_loot_table(
    tables: &Entries<'_, LootTable>,
    entity_type: EntityType,
    chosen: Option<&DeathLootTable>,
    name: &mut String,
) -> Option<Id<LootTable>> {
    let location = match chosen {
        Some(DeathLootTable(key)) => key.location().as_location(),
        None => {
            let kind = ResourceLocation::parse(entity_type.as_static_str())?;
            name.clear();
            write!(name, "{}:entities/{}", kind.namespace(), kind.path()).ok()?;
            ResourceLocation::parse(name)?
        }
    };
    let table = tables.by_name(location);
    if table.is_none() {
        tracing::warn!("a mob drops nothing: there is no loot table {location}");
    }
    table
}
