use crate::SlotView;
use alloc::vec;
use alloc::vec::Vec;

#[derive(Clone, Debug)]
pub struct ClientView {
    entries: Vec<SlotView>,
    cursor: SlotView,
}

impl ClientView {
    #[must_use]
    pub fn new(len: usize) -> Self {
        Self {
            entries: vec![SlotView::Unknown; len],
            cursor: SlotView::Unknown,
        }
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn forget(&mut self) {
        self.entries.fill(SlotView::Unknown);
        self.cursor = SlotView::Unknown;
    }

    #[must_use]
    pub fn entry(&self, slot: ViewSlot) -> Option<&SlotView> {
        match slot {
            ViewSlot::Menu(index) => self.entries.get(index),
            ViewSlot::Cursor => Some(&self.cursor),
        }
    }

    #[must_use]
    pub fn entries(&self) -> &[SlotView] {
        &self.entries
    }

    pub fn entry_mut(&mut self, slot: ViewSlot) -> Option<&mut SlotView> {
        match slot {
            ViewSlot::Menu(index) => self.entries.get_mut(index),
            ViewSlot::Cursor => Some(&mut self.cursor),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewSlot {
    Menu(usize),
    Cursor,
}
