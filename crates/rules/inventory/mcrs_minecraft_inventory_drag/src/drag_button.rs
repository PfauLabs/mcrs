#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DragKind {
    Split,
    Single,
    Full,
}

impl DragKind {
    #[must_use]
    pub fn from_button(button: u8) -> Option<Self> {
        match (button >> 2) & 3 {
            0 => Some(Self::Split),
            1 => Some(Self::Single),
            2 => Some(Self::Full),
            _ => None,
        }
    }

    #[must_use]
    pub fn button(self, stage: DragStage) -> u8 {
        let kind = match self {
            Self::Split => 0,
            Self::Single => 1,
            Self::Full => 2,
        };
        kind << 2 | stage.number()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DragStage {
    Start,
    Entry,
    End,
}

impl DragStage {
    fn number(self) -> u8 {
        match self {
            Self::Start => 0,
            Self::Entry => 1,
            Self::End => 2,
        }
    }

    pub fn from_button(button: u8) -> Option<Self> {
        match button & 3 {
            0 => Some(Self::Start),
            1 => Some(Self::Entry),
            2 => Some(Self::End),
            _ => None,
        }
    }
}
