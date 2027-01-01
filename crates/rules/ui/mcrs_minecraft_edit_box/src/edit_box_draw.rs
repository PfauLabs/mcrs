use mcrs_minecraft_gui_geometry::{GuiPoint, GuiRect};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EditBoxFrame<'a, H = ()> {
    pub rect: GuiRect,
    pub now_ms: u64,
    pub hint: Option<H>,
    pub suggestion: Option<&'a str>,
    pub highlight: EditBoxHighlight,
}

impl<H> EditBoxFrame<'_, H> {
    #[must_use]
    pub const fn new(rect: GuiRect, now_ms: u64) -> Self {
        Self {
            rect,
            now_ms,
            hint: None,
            suggestion: None,
            highlight: EditBoxHighlight::Off,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditBoxHighlight {
    Off,
    On,
}

pub const HINT_COLOR: u32 = 0xFF55_5555;

#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EditBoxPart<'a, H = ()> {
    Frame {
        rect: GuiRect,
        highlighted: bool,
    },
    Text {
        at: GuiPoint,
        text: &'a str,
        start: usize,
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
