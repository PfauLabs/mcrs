use mcrs_minecraft_loot_condition::NamedEntries;

use crate::loot_tables::LootTables;

#[derive(Debug, Clone)]
pub struct BakedLoot {
    pub tables: LootTables,
    pub named: NamedEntries,
}
