use mcrs_minecraft_block::definition::BlockDefinitions;
use mcrs_minecraft_item_registries::registry_names::RegistryNames;
use mcrs_minecraft_loot::context_key_set_keys::ContextKeySet;
use mcrs_minecraft_loot_table::LootTables;
use mcrs_minecraft_registries::Registries;

use crate::baker::Probe;
use crate::loot_issue::LootRejection;
use crate::loot_table_file::ModifierFile;

pub fn check_item_modifier(
    tables: &LootTables,
    definitions: &BlockDefinitions,
    registries: &Registries,
    names: &RegistryNames<'_>,
    file: &ModifierFile,
    key_set: ContextKeySet,
) -> Result<(), LootRejection> {
    Probe {
        definitions,
        registries,
        names,
        entries: tables.entries(),
        closed: tables.reads(),
    }
    .modifier(file, key_set)
}
