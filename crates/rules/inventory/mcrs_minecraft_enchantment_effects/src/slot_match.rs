use mcrs_minecraft_item_equipment::{EquipmentSlot, SlotGroup};

pub(crate) fn holds(group: SlotGroup, slot: EquipmentSlot) -> bool {
    use EquipmentSlot as S;
    use SlotGroup as G;
    match group {
        G::Any => true,
        G::Mainhand => slot == S::MainHand,
        G::Offhand => slot == S::OffHand,
        G::Hand => matches!(slot, S::MainHand | S::OffHand),
        G::Feet => slot == S::Feet,
        G::Legs => slot == S::Legs,
        G::Chest => slot == S::Chest,
        G::Head => slot == S::Head,
        G::Armor => matches!(slot, S::Feet | S::Legs | S::Chest | S::Head | S::Body),
        G::Body => slot == S::Body,
        G::Saddle => slot == S::Saddle,
    }
}

pub(crate) fn matched_slots(groups: &[SlotGroup]) -> Vec<EquipmentSlot> {
    EquipmentSlot::ALL
        .into_iter()
        .filter(|&slot| groups.iter().any(|&group| holds(group, slot)))
        .collect()
}
