use alloc::vec::Vec;

use mcrs_minecraft_enchantment_key::registry_keys::Enchantment;
use mcrs_minecraft_item::Text;
use mcrs_minecraft_item_equipment::SlotGroup;
use mcrs_minecraft_item_key::item_keys::Item;
use mcrs_minecraft_registries::{Refs, Resolved, registry_value};
use serde::{Deserialize, Serialize};

use crate::effects::EnchantmentEffects;

#[registry_value]
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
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
    #[serde(skip_serializing_if = "EnchantmentEffects::is_empty")]
    pub effects: EnchantmentEffects<M>,
}

impl mcrs_minecraft_resource::RegistryValue for EnchantmentFile {
    type Registry = Enchantment;
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EnchantmentCost {
    pub base: u32,
    pub per_level_above_first: u32,
}
