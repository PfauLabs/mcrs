use mcrs_minecraft_loot_condition::add_loot_conditions;
use mcrs_minecraft_registries::Declaration;
use mcrs_minecraft_registry_load::RegistryAdditions;

use crate::loot_table_file::{EntryFile, LootTableFile};
use crate::modifier_file::ModifierFile;

pub fn add_loot_tables(additions: &mut RegistryAdditions) {
    add_loot_conditions(additions);
    additions.declarations.extend([
        Declaration::data::<LootTableFile>().into(),
        Declaration::data::<ModifierFile<EntryFile>>().into(),
    ]);
}
