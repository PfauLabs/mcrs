use mcrs_minecraft_inventory_player::ArmourSlot;
use mcrs_minecraft_inventory_player::EquipSlot;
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
