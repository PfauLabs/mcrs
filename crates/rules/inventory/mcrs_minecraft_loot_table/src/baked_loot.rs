use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_loot_condition::NamedEntries;

use crate::item_rules::ItemRules;
use crate::loot_tables::LootTables;

#[derive(Debug, Clone)]
pub struct BakedLoot {
    pub tables: LootTables,
    pub named: NamedEntries,
}

impl BakedLoot {
    #[must_use]
    pub fn empty(items: ItemTable) -> Self {
        let rules = ItemRules {
            items,
            enchantments: Box::default(),
            book: None,
            enchanted_book: None,
        };
        Self {
            tables: LootTables::new(Box::default(), 0, Box::default(), Box::default(), rules),
            named: NamedEntries::empty(items),
        }
    }
}
