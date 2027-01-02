use crate::list_frame;
use crate::saturate;
use crate::scroll_area::{ScrollArea, ScrollMotion};
use mcrs_minecraft_gui_geometry::GuiRect;

const DEFAULT_ROW_WIDTH: i32 = 220;

#[derive(Clone, Debug, PartialEq)]
pub struct SelectionList {
    rows: usize,
    row_height: i32,
    row_width: i32,
    selected: Option<usize>,
    offset: f64,
}

impl SelectionList {
    #[must_use]
    pub const fn new(rows: usize, row_height: i32) -> Self {
        Self {
            rows,
            row_height,
            row_width: DEFAULT_ROW_WIDTH,
            selected: None,
            offset: 0.0,
        }
    }

    #[must_use]
    pub const fn with_row_width(mut self, row_width: i32) -> Self {
        self.row_width = row_width;
        self
    }

    #[must_use]
    pub const fn rows(&self) -> usize {
        self.rows
    }

    #[must_use]
    pub const fn selected(&self) -> Option<usize> {
        self.selected
    }

    #[must_use]
    pub fn row_rect(&self, area: GuiRect, row: usize) -> Option<GuiRect> {
        if row >= self.rows {
            return None;
        }
        let above = i64::try_from(row).unwrap_or(i64::MAX) * i64::from(self.row_height);
        Some(GuiRect::new(
            list_frame::row_left(area, self.row_width),
            saturate::saturate(i64::from(list_frame::rows_top(area)).saturating_add(above)),
            self.row_width,
            self.row_height,
        ))
    }

    pub fn scroll_area(&self, area: GuiRect) -> ScrollArea {
        let rows = i64::try_from(self.rows).unwrap_or(i64::MAX);
        let rows_height = rows.saturating_mul(i64::from(self.row_height));
        list_frame::scroll_area(
            area,
            self.row_width,
            rows_height,
            self.row_height,
            self.offset,
        )
    }

    pub fn scroll(&mut self, area: GuiRect, motion: ScrollMotion) {
        self.offset = self.scroll_area(area).moved(motion);
    }

    pub fn row_under(&self, area: GuiRect, x: f64, y: f64) -> Option<usize> {
        if self.row_height <= 0 || !list_frame::in_rows(area, self.row_width, x, y) {
            return None;
        }
        let top = f64::from(list_frame::rows_top(area)) - f64::from(self.scroll_area(area).shift());
        let row = libm::floor((y - top) / f64::from(self.row_height));
        (row >= 0.0 && row < self.rows as f64).then_some(row as usize)
    }

    pub fn set_rows(&mut self, area: GuiRect, rows: usize) {
        self.rows = rows;
        self.selected = None;
        self.offset = self.scroll_area(area).offset();
    }

    pub fn select(&mut self, area: GuiRect, row: Option<usize>, keyboard: bool) -> bool {
        let changed = self.selected != row;
        self.selected = row;
        if let Some(row) = row {
            self.reveal(area, row, keyboard);
        }
        changed
    }

    pub fn reveal_selected(&mut self, area: GuiRect, keyboard: bool) {
        if let Some(row) = self.selected {
            self.reveal(area, row, keyboard);
        }
    }

    pub(crate) fn reveal(&mut self, area: GuiRect, row: usize, keyboard: bool) {
        if let Some(rect) = self.row_rect(area, row) {
            self.offset = self
                .scroll_area(area)
                .revealed_row(rect.y, rect.bottom(), keyboard);
        }
    }
}
