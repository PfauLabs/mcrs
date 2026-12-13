use core::ops::Range;
use mcrs_minecraft_gui_geometry::{GuiPoint, GuiRect};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EditBoxFrame<'a, H = EditBoxHint<'a>> {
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EditBoxHint<'a> {
    pub text: &'a str,
    pub color: u32,
}

impl EditBoxHint<'_> {
    pub const DEFAULT_COLOR: u32 = 0xFF55_5555;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditBoxRun {
    pub range: Range<usize>,
    pub color: u32,
}

impl EditBoxRun {
    #[must_use]
    pub const fn new(range: Range<usize>, color: u32) -> Self {
        Self { range, color }
    }
}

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
