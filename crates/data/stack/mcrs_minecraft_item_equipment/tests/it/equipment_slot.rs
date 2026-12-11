use mcrs_minecraft_item_equipment::EquipmentSlot;
use mcrs_minecraft_item_equipment::UnknownEquipmentSlot;

#[test]
fn each_slot_name_is_its_serde_name_and_parses_back() {
    for slot in EquipmentSlot::ALL {
        assert_eq!(
            serde_json::to_string(&slot).ok(),
            Some(format!("\"{}\"", slot.name()))
        );
        assert_eq!(slot.name().parse(), Ok(slot));
    }
    assert_eq!("tail".parse::<EquipmentSlot>(), Err(UnknownEquipmentSlot));
}
