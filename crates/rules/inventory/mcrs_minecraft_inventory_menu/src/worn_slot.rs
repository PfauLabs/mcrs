use mcrs_minecraft_inventory_player::ArmourSlot;
use mcrs_minecraft_inventory_player::EquipSlot;
use mcrs_minecraft_inventory_player::OFF_HAND;
use mcrs_minecraft_item_equipment::EquipmentSlot;

#[must_use]
pub const fn worn_slot(slot: EquipmentSlot) -> Option<EquipSlot> {
    match slot {
        EquipmentSlot::Feet => Some(EquipSlot::Armour(ArmourSlot::Feet)),
        EquipmentSlot::Legs => Some(EquipSlot::Armour(ArmourSlot::Legs)),
        EquipmentSlot::Chest => Some(EquipSlot::Armour(ArmourSlot::Chest)),
        EquipmentSlot::Head => Some(EquipSlot::Armour(ArmourSlot::Head)),
        EquipmentSlot::OffHand => Some(EquipSlot::OffHand),
        _ => None,
    }
}

#[must_use]
pub const fn inventory_index(slot: EquipmentSlot, selected: u8) -> Option<u16> {
    if matches!(slot, EquipmentSlot::MainHand) {
        return Some(selected as u16);
    }
    match worn_slot(slot) {
        Some(EquipSlot::Armour(armour)) => Some(armour.index()),
        Some(EquipSlot::OffHand) => Some(OFF_HAND),
        None => None,
    }
}
