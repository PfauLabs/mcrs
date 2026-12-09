use mcrs_minecraft_container_click::{QuickCraftButton, QuickCraftKind, QuickCraftStage};

#[test]
fn quick_craft_button_round_trips_every_valid_mask() {
    let valid = [
        (0, QuickCraftKind::Split, QuickCraftStage::Header),
        (1, QuickCraftKind::Split, QuickCraftStage::Slot),
        (2, QuickCraftKind::Split, QuickCraftStage::End),
        (4, QuickCraftKind::Single, QuickCraftStage::Header),
        (5, QuickCraftKind::Single, QuickCraftStage::Slot),
        (6, QuickCraftKind::Single, QuickCraftStage::End),
        (8, QuickCraftKind::Full, QuickCraftStage::Header),
        (9, QuickCraftKind::Full, QuickCraftStage::Slot),
        (10, QuickCraftKind::Full, QuickCraftStage::End),
    ];
    for (byte, kind, stage) in valid {
        let button = QuickCraftButton::try_from(byte).unwrap();
        assert_eq!(button.kind, kind, "{byte}");
        assert_eq!(button.stage, stage, "{byte}");
        assert_eq!(u8::from(button), byte);
    }

    for byte in [3, 7, 12, 15] {
        assert_eq!(QuickCraftButton::try_from(byte), Err(byte));
    }

    let button = QuickCraftButton::try_from(0b0001_0110).unwrap();
    assert_eq!(button.kind, QuickCraftKind::Single);
    assert_eq!(button.stage, QuickCraftStage::End);
}
