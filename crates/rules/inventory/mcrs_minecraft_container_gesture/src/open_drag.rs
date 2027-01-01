use mcrs_minecraft_inventory_drag::{DragKind, EntrySet};

use crate::gesture_button::GestureButton;
use crate::press_kind::PressKind;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct OpenDrag {
    kind: DragKind,
    opened_by: PressKind,
    button: GestureButton,
    pub(crate) entries: EntrySet,
}

impl OpenDrag {
    pub(crate) fn new(kind: DragKind, opened_by: PressKind, button: GestureButton) -> Self {
        Self {
            kind,
            opened_by,
            button,
            entries: EntrySet::new(),
        }
    }

    pub(crate) fn kind(self) -> DragKind {
        self.kind
    }

    pub(crate) fn opened_by(self) -> PressKind {
        self.opened_by
    }

    pub(crate) fn button(self) -> GestureButton {
        self.button
    }
}
