use mcrs_minecraft_enchantment_key::registry_keys::Enchantment;
use mcrs_minecraft_item::Text;
use mcrs_minecraft_item_equipment::SlotGroup;
use mcrs_minecraft_item_key::item_keys::Item;
use mcrs_minecraft_registries::{Refs, Resolved, registry_value};
use serde::{Deserialize, Serialize};

use mcrs_minecraft_nbt::nbt_tag::NbtTag;

#[registry_value]
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct EnchantmentFile<M: Refs = Resolved> {
    pub description: Text<M>,
    pub min_cost: EnchantmentCost,
    pub max_cost: EnchantmentCost,
    pub anvil_cost: u32,
    pub slots: Vec<SlotGroup>,
    pub supported_items: M::Set<Item>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub primary_items: Option<M::Set<Item>>,
    pub weight: u32,
    pub max_level: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exclusive_set: Option<M::Set<Enchantment>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effects: Option<NbtTag>,
}

impl mcrs_minecraft_resource::RegistryValue for EnchantmentFile {
    type Registry = Enchantment;
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EnchantmentCost {
    pub base: u32,
    pub per_level_above_first: u32,
}
