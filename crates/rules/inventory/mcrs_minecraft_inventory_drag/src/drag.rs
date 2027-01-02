use crate::{DragKind, EntrySet};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Drag {
    kind: Option<DragKind>,
    entries: EntrySet,
}

impl Drag {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            kind: None,
            entries: EntrySet::new(),
        }
    }

    #[must_use]
    pub fn kind(&self) -> Option<DragKind> {
        self.kind
    }

    #[must_use]
    pub fn entries(&self) -> EntrySet {
        self.entries
    }

    pub fn open(&mut self, kind: DragKind) {
        *self = Self {
            kind: Some(kind),
            entries: EntrySet::new(),
        };
    }

    pub fn reset(&mut self) {
        *self = Self::new();
    }

    pub fn insert(&mut self, index: u16) {
        self.entries.insert(index);
    }
}
