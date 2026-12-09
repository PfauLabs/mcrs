use mcrs_minecraft_block::definition::BlockDefinitions;
use mcrs_minecraft_item_registries::registry_names::RegistryNames;
use mcrs_minecraft_loot::context_key_set_keys::ContextKeySet;
use mcrs_minecraft_loot_condition_bake::ConditionFile;
use mcrs_minecraft_loot_table::LootTables;
use mcrs_minecraft_registries::Registries;

use crate::bake_predicate::bake_predicate;
use crate::loot_issue::LootRejection;

pub fn check_predicate(
    tables: &LootTables,
    definitions: &BlockDefinitions,
    registries: &Registries,
    names: &RegistryNames<'_>,
    file: &ConditionFile,
    key_set: ContextKeySet,
) -> Result<(), LootRejection> {
    bake_predicate(tables, definitions, registries, names, file, key_set).map(|_| ())
}
