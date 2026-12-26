use crate::SlotView;
use alloc::vec::Vec;

const UNKNOWN: &SlotView = &SlotView::Unknown;
const EMPTY: &SlotView = &SlotView::Stack(None);

#[derive(Clone, Debug)]
pub struct ClientView {
    len: usize,
    rest: Rest,
    differing: Vec<(usize, SlotView)>,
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
            differing: Vec::new(),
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
        self.differing = Vec::new();
        self.cursor = SlotView::Unknown;
    }

    pub fn fill_empty(&mut self) {
        self.rest = Rest::Empty;
        self.differing.clear();
        self.cursor = SlotView::Stack(None);
    }

    #[must_use]
    pub fn entry(&self, slot: ViewSlot) -> Option<&SlotView> {
        match slot {
            ViewSlot::Menu(index) if index < self.len => Some(match self.find(index) {
                Ok(at) => self
                    .differing
                    .get(at)
                    .map_or(self.rest.view(), |(_, view)| view),
                Err(_) => self.rest.view(),
            }),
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
        match self.find(index) {
            Ok(at) if self.rest.is(&view) => {
                self.differing.remove(at);
            }
            Ok(at) => {
                if let Some((_, held)) = self.differing.get_mut(at) {
                    *held = view;
                }
            }
            Err(at) if !self.rest.is(&view) => {
                self.differing.reserve_exact(1);
                self.differing.insert(at, (index, view));
            }
            Err(_) => {}
        }
        true
    }

    fn find(&self, index: usize) -> Result<usize, usize> {
        self.differing.binary_search_by_key(&index, |&(at, _)| at)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewSlot {
    Menu(usize),
    Cursor,
}
