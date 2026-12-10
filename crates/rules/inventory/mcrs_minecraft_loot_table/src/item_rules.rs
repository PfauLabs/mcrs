use mcrs_minecraft_enchantment_key::registry_keys::Enchantment;
use mcrs_minecraft_item_component::Kind;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_resource_id::Id;

#[derive(Debug, Clone)]
pub struct ItemRules {
    pub items: ItemTable,
    pub enchantments: Box<[EnchantmentRule]>,
    pub book: Option<Kind>,
    pub enchanted_book: Option<Kind>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnchantmentRule {
    pub id: Id<Enchantment>,
    pub max_level: u32,
    pub supported: Box<[Kind]>,
}

impl EnchantmentRule {
    pub(crate) fn supports(&self, kind: Kind) -> bool {
        self.supported.binary_search(&kind).is_ok()
    }
}

impl ItemRules {
    pub(crate) fn enchantment(&self, id: Id<Enchantment>) -> Option<&EnchantmentRule> {
        self.enchantments.get(id.index())
    }
}
