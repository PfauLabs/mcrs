use alloc::vec::Vec;

use mcrs_minecraft_codec::{Bounded, Int, NonNegativeInt, is_default};
use mcrs_minecraft_enchantment_key::registry_keys::Enchantment;
use mcrs_minecraft_item::Text;
use mcrs_minecraft_item_equipment::SlotGroup;
use mcrs_minecraft_item_key::item_keys::Item;
use mcrs_minecraft_registries::{Refs, Resolved, registry_value};
use serde::{Deserialize, Serialize};

use crate::effects::EnchantmentEffectsFile;

#[registry_value]
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(bound(
    serialize = "Text<M>: Serialize, M::Set<Item>: Serialize, \
                 M::Set<Enchantment>: Serialize + Default + PartialEq, \
                 EnchantmentEffectsFile<M>: Serialize + Default + PartialEq",
    deserialize = "Text<M>: Deserialize<'de>, M::Set<Item>: Deserialize<'de>, \
                   M::Set<Enchantment>: Deserialize<'de> + Default, \
                   EnchantmentEffectsFile<M>: Deserialize<'de>"
))]
pub struct EnchantmentFile<M: Refs = Resolved> {
    pub description: Text<M>,
    pub min_cost: EnchantmentCost,
    pub max_cost: EnchantmentCost,
    pub anvil_cost: NonNegativeInt,
    pub slots: Vec<SlotGroup>,
    pub supported_items: M::Set<Item>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub primary_items: Option<M::Set<Item>>,
    pub weight: Bounded<1, 1024>,
    pub max_level: Bounded<1, 255>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub exclusive_set: M::Set<Enchantment>,
    #[serde(skip_serializing_if = "is_default")]
    pub effects: EnchantmentEffectsFile<M>,
}

impl mcrs_minecraft_resource::RegistryValue for EnchantmentFile {
    type Registry = Enchantment;
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EnchantmentCost {
    pub base: Int,
    pub per_level_above_first: Int,
}
