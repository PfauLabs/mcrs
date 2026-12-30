use crate::SlotView;
use mcrs_minecraft_numeric::{ByFirst, OnEqual, SortedVec};

const UNKNOWN: &SlotView = &SlotView::Unknown;
const EMPTY: &SlotView = &SlotView::Stack(None);

#[derive(Clone, Debug)]
pub struct ClientView {
    len: usize,
    rest: Rest,
    differing: SortedVec<(usize, SlotView), ByFirst>,
    cursor: SlotView,
}

#[derive(Clone, Copy, Debug)]
enum Rest {
    Unknown,
    Empty,
}

impl Rest {
    fn view(self) -> &'static SlotView {
        match self {
            Self::Unknown => UNKNOWN,
            Self::Empty => EMPTY,
        }
    }

    fn is(self, view: &SlotView) -> bool {
        matches!(
            (self, view),
            (Self::Unknown, SlotView::Unknown) | (Self::Empty, SlotView::Stack(None))
        )
    }
}

impl ClientView {
    #[must_use]
    pub fn new(len: usize) -> Self {
        Self {
            len,
            rest: Rest::Unknown,
            differing: SortedVec::new(),
            cursor: SlotView::Unknown,
        }
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.len
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn forget(&mut self) {
        self.rest = Rest::Unknown;
        self.differing = SortedVec::new();
        self.cursor = SlotView::Unknown;
    }

    pub fn fill_empty(&mut self) {
        self.rest = Rest::Empty;
        self.differing = SortedVec::new();
        self.cursor = SlotView::Stack(None);
    }

    #[must_use]
    pub fn entry(&self, slot: ViewSlot) -> Option<&SlotView> {
        match slot {
            ViewSlot::Menu(index) if index < self.len => {
                Some((self.differing.find(&index)).map_or(self.rest.view(), |(_, view)| view))
            }
            ViewSlot::Menu(_) => None,
            ViewSlot::Cursor => Some(&self.cursor),
        }
    }

    pub fn set(&mut self, slot: ViewSlot, view: SlotView) -> bool {
        let index = match slot {
            ViewSlot::Menu(index) if index < self.len => index,
            ViewSlot::Menu(_) => return false,
            ViewSlot::Cursor => {
                self.cursor = view;
                return true;
            }
        };
        if self.rest.is(&view) {
            self.differing.remove(&index);
            return true;
        }
        self.differing.insert_exact((index, view), OnEqual::Replace);
        true
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewSlot {
    Menu(usize),
    Cursor,
}
