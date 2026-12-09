use crate::edit_box_hint::EditBoxHint;
use mcrs_minecraft_gui_geometry::GuiPoint;
use mcrs_minecraft_gui_geometry::GuiRect;

#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EditBoxPart<'a, H = EditBoxHint<'a>> {
    Frame {
        rect: GuiRect,
        highlighted: bool,
    },
    Text {
        at: GuiPoint,
        text: &'a str,
        color: u32,
    },
    Hint {
        at: GuiPoint,
        hint: H,
    },
    Suggestion {
        at: GuiPoint,
        text: &'a str,
        color: u32,
    },
    Selection {
        rect: GuiRect,
        invert: bool,
    },
    CaretBar {
        rect: GuiRect,
        color: u32,
    },
    CaretUnderscore {
        at: GuiPoint,
        color: u32,
    },
}
