use mcrs_minecraft_inventory_player::{ArmourSlot, OFF_HAND};
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct PlayerFile {
    #[serde(rename = "Inventory", default)]
    pub(crate) inventory: Vec<NbtCompound>,
    #[serde(rename = "SelectedItemSlot", default)]
    pub(crate) selected_item_slot: i32,
    #[serde(default, skip_serializing_if = "NbtCompound::is_empty")]
    pub(crate) equipment: NbtCompound,
}

pub const INVENTORY_KEY: &str = "Inventory";
pub(crate) const SELECTED_KEY: &str = "SelectedItemSlot";
pub(crate) const EQUIPMENT_KEY: &str = "equipment";
pub const FILE_KEYS: [&str; 3] = [INVENTORY_KEY, SELECTED_KEY, EQUIPMENT_KEY];

pub(crate) const EQUIPMENT: [EquipmentKey; 5] = [
    EquipmentKey {
        key: "offhand",
        index: OFF_HAND,
    },
    EquipmentKey {
        key: "feet",
        index: ArmourSlot::Feet.index(),
    },
    EquipmentKey {
        key: "legs",
        index: ArmourSlot::Legs.index(),
    },
    EquipmentKey {
        key: "chest",
        index: ArmourSlot::Chest.index(),
    },
    EquipmentKey {
        key: "head",
        index: ArmourSlot::Head.index(),
    },
];

pub(crate) struct EquipmentKey {
    pub(crate) key: &'static str,
    pub(crate) index: u16,
}

pub(crate) fn is_slot_key(key: &str) -> bool {
    EQUIPMENT.iter().any(|equipment| equipment.key == key)
}
