use mcrs_minecraft_client_widget::GuiRect;

use crate::CreativeGeometry;
use crate::CreativeTabKind;
use crate::CreativeThumb;
use crate::creative_hit::GRID_COLUMNS;
use crate::creative_hit::GRID_ROWS;
use crate::creative_hit::GRID_SLOTS;

const SCROLL_TRAVEL: f64 = 95.0;
const DRAG_OFFSET: f64 = 25.5;
const DRAG_TRAVEL: f64 = 97.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CreativeRows {
    kind: CreativeTabKind,
    content_len: usize,
}

impl CreativeRows {
    #[must_use]
    pub const fn of(kind: CreativeTabKind, content_len: usize) -> Self {
        Self { kind, content_len }
    }

    #[must_use]
    pub const fn can_scroll(self) -> bool {
        self.kind.has_scroll_bar() && self.content_len > GRID_SLOTS as usize
    }

    #[must_use]
    pub fn first_row(self, scroll: f64) -> i32 {
        ((scroll * f64::from(self.row_count()) + 0.5).floor() as i32).max(0)
    }

    #[must_use]
    pub fn content_index(self, scroll: f64, slot: u16) -> Option<usize> {
        (slot < GRID_SLOTS).then_some(())?;
        let first_row = usize::try_from(self.first_row(scroll)).ok()?;
        let columns = usize::from(GRID_COLUMNS);
        first_row
            .checked_mul(columns)?
            .checked_add(usize::from(slot))
    }

    #[must_use]
    pub fn wheel(self, scroll: f64, vertical: f64) -> f64 {
        if !self.can_scroll() {
            return scroll;
        }
        let rows = f64::from(self.row_count());
        (scroll - vertical / rows).clamp(0.0, 1.0)
    }

    #[must_use]
    pub fn drag(self, scroll: f64, top: i32, mouse_y: f64) -> f64 {
        if !self.can_scroll() {
            return scroll;
        }
        ((mouse_y - f64::from(top) - DRAG_OFFSET) / DRAG_TRAVEL).clamp(0.0, 1.0)
    }

    #[must_use]
    pub fn keep_first_row(self, before: Self, scroll: f64) -> f64 {
        let first_row = before.first_row(scroll);
        let rows = self.row_count();
        if rows >= 1 {
            (f64::from(first_row) / f64::from(rows)).clamp(0.0, 1.0)
        } else {
            0.0
        }
    }

    #[must_use]
    pub fn thumb(self, scroll: f64) -> Option<CreativeThumb> {
        if !self.kind.has_scroll_bar() {
            return None;
        }
        let sprite = if self.can_scroll() {
            CreativeGeometry::SCROLLER
        } else {
            CreativeGeometry::SCROLLER_DISABLED
        };
        let offset = (SCROLL_TRAVEL * scroll).floor() as i32;
        let bar = CreativeGeometry::SCROLL_BAR;
        Some(CreativeThumb {
            rect: GuiRect::new(bar.x, bar.y.saturating_add(offset), 12, 15),
            sprite,
        })
    }

    const fn row_count(self) -> i32 {
        let rows = self.content_len.div_ceil(GRID_COLUMNS as usize);
        let rows = if rows > i32::MAX as usize {
            i32::MAX
        } else {
            rows as i32
        };
        rows.saturating_sub(GRID_ROWS as i32)
    }
}
