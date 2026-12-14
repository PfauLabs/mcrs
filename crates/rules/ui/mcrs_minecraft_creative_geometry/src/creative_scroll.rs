use crate::CreativeTabKind;
use crate::creative_hit::{GRID_COLUMNS, GRID_ROWS, GRID_SLOTS};
use mcrs_minecraft_gui_geometry::GuiRect;
use mcrs_minecraft_resource::{ResourceLocation, rl};

pub(crate) const SCROLL_BAR: GuiRect = GuiRect::new(175, 18, 14, 112);
pub(crate) const SCROLLER: ResourceLocation<'static> =
    rl!("minecraft:container/creative_inventory/scroller");
pub(crate) const SCROLLER_DISABLED: ResourceLocation<'static> =
    rl!("minecraft:container/creative_inventory/scroller_disabled");
const SCROLL_TRAVEL: f64 = 95.0;
const DRAG_OFFSET: f64 = 25.5;
const DRAG_TRAVEL: f64 = 97.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CreativeScroll {
    kind: CreativeTabKind,
    content_len: usize,
    fraction: f64,
}

impl CreativeScroll {
    #[must_use]
    pub const fn top(kind: CreativeTabKind, content_len: usize) -> Self {
        Self {
            kind,
            content_len,
            fraction: 0.0,
        }
    }

    #[must_use]
    pub const fn fraction(self) -> f64 {
        self.fraction
    }

    #[must_use]
    pub const fn can_scroll(self) -> bool {
        self.kind.has_scroll_bar() && self.content_len > GRID_SLOTS as usize
    }

    pub fn wheel(&mut self, vertical: f64) {
        if !self.can_scroll() {
            return;
        }
        let rows = f64::from(self.row_count());
        self.fraction = (self.fraction - vertical / rows).clamp(0.0, 1.0);
    }

    pub fn drag(&mut self, top: i32, mouse_y: f64) {
        if !self.can_scroll() {
            return;
        }
        self.fraction = ((mouse_y - f64::from(top) - DRAG_OFFSET) / DRAG_TRAVEL).clamp(0.0, 1.0);
    }

    pub fn change_content(&mut self, content_len: usize) {
        let first_row = self.first_row();
        self.content_len = content_len;
        let rows = self.row_count();
        self.fraction = if rows >= 1 {
            (f64::from(first_row) / f64::from(rows)).clamp(0.0, 1.0)
        } else {
            0.0
        };
    }

    #[must_use]
    pub fn content_index(self, slot: u16) -> Option<usize> {
        (slot < GRID_SLOTS).then_some(())?;
        let first_row = usize::try_from(self.first_row()).ok()?;
        let columns = usize::from(GRID_COLUMNS);
        first_row
            .checked_mul(columns)?
            .checked_add(usize::from(slot))
    }

    #[must_use]
    pub fn thumb(self) -> Option<CreativeThumb> {
        if !self.kind.has_scroll_bar() {
            return None;
        }
        let sprite = if self.can_scroll() {
            SCROLLER
        } else {
            SCROLLER_DISABLED
        };
        let offset = (SCROLL_TRAVEL * self.fraction).floor() as i32;
        Some(CreativeThumb {
            rect: GuiRect::new(SCROLL_BAR.x, SCROLL_BAR.y.saturating_add(offset), 12, 15),
            sprite,
        })
    }

    fn first_row(self) -> i32 {
        ((self.fraction * f64::from(self.row_count()) + 0.5).floor() as i32).max(0)
    }

    const fn row_count(self) -> i32 {
        let columns = GRID_COLUMNS as usize;
        let extra = if self.content_len.is_multiple_of(columns) {
            0
        } else {
            1
        };
        let rows = self.content_len / columns + extra;
        let rows = if rows > i32::MAX as usize {
            i32::MAX
        } else {
            rows as i32
        };
        rows.saturating_sub(GRID_ROWS as i32)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CreativeThumb {
    pub rect: GuiRect,
    pub sprite: ResourceLocation<'static>,
}
