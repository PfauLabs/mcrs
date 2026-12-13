use mcrs_minecraft_inventory_drag::{DragKind, DragStage};

#[test]
fn drag_button_decodes_stage_and_kind() {
    let valid = [
        (0, DragKind::Split, DragStage::Start),
        (1, DragKind::Split, DragStage::Entry),
        (2, DragKind::Split, DragStage::End),
        (4, DragKind::Single, DragStage::Start),
        (5, DragKind::Single, DragStage::Entry),
        (6, DragKind::Single, DragStage::End),
        (8, DragKind::Full, DragStage::Start),
        (9, DragKind::Full, DragStage::Entry),
        (10, DragKind::Full, DragStage::End),
        (0b0001_0110, DragKind::Single, DragStage::End),
    ];
    for (button, kind, stage) in valid {
        assert_eq!(DragKind::from_button(button), Some(kind), "{button}");
        assert_eq!(DragStage::from_button(button), Some(stage), "{button}");
        assert_eq!(kind.button(stage), button & 0b1111, "{button}");
    }

    let invalid_stage = [3, 7, 11, 15];
    for button in invalid_stage {
        assert_eq!(DragStage::from_button(button), None, "{button}");
    }
    let invalid_kind = [12, 13, 14, 15];
    for button in invalid_kind {
        assert_eq!(DragKind::from_button(button), None, "{button}");
    }
}
