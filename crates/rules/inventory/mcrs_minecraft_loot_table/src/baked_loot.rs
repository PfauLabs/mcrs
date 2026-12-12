use mcrs_minecraft_loot_condition::NamedEntries;

use crate::loot_tables::LootTables;

#[derive(Debug, Clone)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::resource::Resource))]
pub struct BakedLoot {
    pub tables: LootTables,
    pub named: NamedEntries,
}
