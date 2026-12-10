use alloc::string::String;
use alloc::vec::Vec;
use core::f64::consts::{FRAC_PI_2, TAU};

use crate::navigation::TabDirection;
use crate::saturate;
use mcrs_minecraft_gui_geometry::GuiExtent;
use mcrs_minecraft_gui_geometry::GuiPoint;
use mcrs_minecraft_gui_geometry::GuiRect;
use mcrs_minecraft_gui_geometry::LINE_HEIGHT;

const BAR_HEIGHT: i32 = 24;
const MAX_BAR_WIDTH: i32 = 400;
const BAR_MARGIN: i32 = 28;
const LABEL_INSET: i32 = 1;
const OTHER_LABEL_TOP: i32 = 3;
const BACKGROUND_INSET: i32 = 2;
const LINE_ABOVE_BOTTOM: i32 = 2;
const SEPARATOR_HEIGHT: i32 = 2;
const CONTENT_TOP_SHARE: i32 = 6;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tab {
    pub label: String,
    pub active: bool,
}

impl Tab {
    const fn label_color(&self) -> u32 {
        if self.active {
            CaptionLayout::WHITE
        } else {
            CaptionLayout::INACTIVE
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TabInput {
    Press { x: f64 },
    Digit(u8),
    Cycle(TabDirection),
    Beside(TabDirection),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabOutcome {
    Missed,
    Kept,
    Changed(usize),
}

#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TabFrame {
    pub bounds: GuiRect,
    pub label: CaptionLayout,
    pub label_color: u32,
    pub background: Option<GuiRect>,
    pub line: Option<GuiRect>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TabBar {
    tabs: Vec<Tab>,
    current: usize,
}

impl TabBar {
    #[must_use]
    pub const fn new(tabs: Vec<Tab>) -> Self {
        Self { tabs, current: 0 }
    }

    #[must_use]
    pub fn tabs(&self) -> &[Tab] {
        &self.tabs
    }

    #[must_use]
    pub const fn current(&self) -> usize {
        self.current
    }

    fn set_current(&mut self, tab: usize) {
        if tab < self.tabs.len() {
            self.current = tab;
        }
    }

    #[must_use]
    pub fn menu_rect(&self, screen_width: i32) -> GuiRect {
        let bar_width = (i64::from(screen_width.min(MAX_BAR_WIDTH)) - i64::from(BAR_MARGIN)).max(0);
        let count = i64::try_from(self.tabs.len()).unwrap_or(i64::MAX);
        let tab_width = even(bar_width.checked_div_euclid(count).unwrap_or(0));
        let left = even((i64::from(screen_width) - bar_width).div_euclid(2));
        GuiRect::new(
            saturate::saturate(left),
            0,
            saturate::saturate(tab_width.saturating_mul(count)),
            BAR_HEIGHT,
        )
    }

    fn tab_rect(&self, bar: GuiRect, tab: usize) -> Option<GuiRect> {
        self.tabs.get(tab)?;
        let width = self.tab_width(bar);
        let left = i64::from(bar.x) + i64::try_from(tab).ok()? * i64::from(width);
        Some(GuiRect::new(
            saturate::saturate(left),
            bar.y,
            width,
            bar.height,
        ))
    }

    fn label_layout(
        &self,
        bar: GuiRect,
        tab: usize,
        text_width: i32,
        now_ms: u64,
    ) -> Option<CaptionLayout> {
        let rect = self.tab_rect(bar, tab)?;
        let top = if tab == self.current {
            0
        } else {
            OTHER_LABEL_TOP
        };
        let area = GuiRect::new(
            rect.x.saturating_add(LABEL_INSET),
            rect.y.saturating_add(top),
            rect.width.saturating_sub(LABEL_INSET.saturating_mul(2)),
            rect.height.saturating_sub(top),
        );
        let centre =
            saturate::saturate((i64::from(area.x) + i64::from(area.right())).div_euclid(2));
        Some(CaptionLayout::label(area, centre, text_width, now_ms))
    }

    fn current_background(&self, bar: GuiRect) -> Option<GuiRect> {
        let rect = self.tab_rect(bar, self.current)?;
        Some(GuiRect::new(
            rect.x.saturating_add(BACKGROUND_INSET),
            rect.y.saturating_add(BACKGROUND_INSET),
            rect.width
                .saturating_sub(BACKGROUND_INSET.saturating_mul(2)),
            rect.height.saturating_sub(BACKGROUND_INSET),
        ))
    }

    fn current_line(&self, bar: GuiRect, label_width: i32) -> Option<GuiRect> {
        let rect = self.tab_rect(bar, self.current)?;
        let width = label_width.min(
            rect.width
                .saturating_sub(BACKGROUND_INSET.saturating_mul(2)),
        );
        let left = i64::from(rect.x) + (i64::from(rect.width) - i64::from(width)).div_euclid(2);
        Some(GuiRect::new(
            saturate::saturate(left),
            rect.bottom().saturating_sub(LINE_ABOVE_BOTTOM),
            width,
            1,
        ))
    }

    #[must_use]
    pub fn separators(bar: GuiRect, screen_width: i32) -> [GuiRect; 2] {
        let top = bar.bottom().saturating_sub(LINE_ABOVE_BOTTOM);
        let right = bar.right();
        [
            GuiRect::new(0, top, bar.x, SEPARATOR_HEIGHT),
            GuiRect::new(
                right,
                top,
                screen_width.saturating_sub(right),
                SEPARATOR_HEIGHT,
            ),
        ]
    }

    #[must_use]
    pub fn content_area(screen: GuiExtent, footer_height: i32) -> GuiRect {
        GuiRect::new(
            0,
            BAR_HEIGHT,
            screen.width,
            screen
                .height
                .saturating_sub(footer_height)
                .saturating_sub(BAR_HEIGHT),
        )
    }

    #[must_use]
    pub fn content_origin(screen: GuiExtent, footer_height: i32, layout: GuiExtent) -> GuiPoint {
        let area = Self::content_area(screen, footer_height);
        GuiPoint::new(
            area.width.saturating_sub(layout.width) / 2,
            area.y
                .saturating_add(area.height.saturating_sub(layout.height) / CONTENT_TOP_SHARE),
        )
    }

    #[must_use]
    pub fn tab_frame(
        &self,
        bar: GuiRect,
        tab: usize,
        label_width: i32,
        now_ms: u64,
    ) -> Option<TabFrame> {
        let bounds = self.tab_rect(bar, tab)?;
        let label = self.label_layout(bar, tab, label_width, now_ms)?;
        let is_current = tab == self.current;
        Some(TabFrame {
            bounds,
            label,
            label_color: self.tabs.get(tab)?.label_color(),
            background: self.current_background(bar).filter(|_| is_current),
            line: self.current_line(bar, label_width).filter(|_| is_current),
        })
    }

    pub fn apply(&mut self, bar: GuiRect, input: TabInput) -> TabOutcome {
        let target = match input {
            TabInput::Press { x } => self.tab_at(bar, x).filter(|tab| self.is_active(*tab)),
            TabInput::Digit(digit) => self.digit_target(digit),
            TabInput::Cycle(direction) => self.cycled(direction),
            TabInput::Beside(direction) => self.beside(direction),
        };
        match target {
            None => TabOutcome::Missed,
            Some(tab) if tab == self.current => TabOutcome::Kept,
            Some(tab) => {
                self.set_current(tab);
                TabOutcome::Changed(tab)
            }
        }
    }

    pub fn tab_at(&self, bar: GuiRect, x: f64) -> Option<usize> {
        let width = self.tab_width(bar);
        if width <= 0 {
            return None;
        }
        let tab = libm::floor((x - f64::from(bar.x)) / f64::from(width));
        (tab >= 0.0 && tab < self.tabs.len() as f64).then_some(tab as usize)
    }

    fn is_active(&self, tab: usize) -> bool {
        self.tabs.get(tab).is_some_and(|tab| tab.active)
    }

    fn digit_target(&self, digit: u8) -> Option<usize> {
        let index = usize::from(digit).checked_sub(1).unwrap_or(9);
        let tab = index.min(self.tabs.len().checked_sub(1)?);
        self.is_active(tab).then_some(tab)
    }

    fn cycled(&self, direction: TabDirection) -> Option<usize> {
        let count = self.tabs.len();
        (1..count)
            .map(|step| match direction {
                TabDirection::Forward => (self.current + step) % count,
                TabDirection::Backward => (self.current + count - step) % count,
            })
            .find(|tab| self.is_active(*tab))
    }

    fn beside(&self, direction: TabDirection) -> Option<usize> {
        match direction {
            TabDirection::Forward => {
                (self.current.saturating_add(1)..self.tabs.len()).find(|tab| self.is_active(*tab))
            }
            TabDirection::Backward => (0..self.current).rev().find(|tab| self.is_active(*tab)),
        }
    }

    fn tab_width(&self, bar: GuiRect) -> i32 {
        let count = i32::try_from(self.tabs.len()).unwrap_or(i32::MAX);
        bar.width.checked_div_euclid(count).unwrap_or(0)
    }
}

fn even(value: i64) -> i64 {
    value.saturating_add(value.rem_euclid(2))
}

#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CaptionLayout {
    pub origin: GuiPoint,
    pub clip: Option<GuiRect>,
    pub scrolls: bool,
}

impl CaptionLayout {
    pub const WHITE: u32 = 0xFFFF_FFFF;
    pub const INACTIVE: u32 = 0xFFA0_A0A0;

    #[must_use]
    pub const fn unclipped(origin: GuiPoint) -> Self {
        Self {
            origin,
            clip: None,
            scrolls: false,
        }
    }

    #[must_use]
    pub fn label(area: GuiRect, centre: i32, text_width: i32, now_ms: u64) -> CaptionLayout {
        if text_width > area.width {
            return Self::scrolled(area, text_width, now_ms);
        }
        let left = i64::from(area.x);
        let right = left + i64::from(area.width);
        let half = i64::from(text_width / 2);
        let low = left + half;
        let high = right - half;
        let centre = i64::from(centre);
        let clamped = if centre < low { low } else { centre.min(high) };
        CaptionLayout {
            origin: GuiPoint::new(saturate::saturate(clamped - half), text_top(area)),
            clip: Some(area),
            scrolls: false,
        }
    }

    #[must_use]
    pub fn scrolled(area: GuiRect, text_width: i32, now_ms: u64) -> CaptionLayout {
        let overflow = text_width.saturating_sub(area.width).max(0);
        CaptionLayout {
            origin: GuiPoint::new(
                area.x.saturating_sub(label_scroll_offset(overflow, now_ms)),
                text_top(area),
            ),
            clip: Some(area),
            scrolls: true,
        }
    }
}

fn label_scroll_offset(overflow: i32, now_ms: u64) -> i32 {
    let overflow = f64::from(overflow);
    let period = (overflow * 0.5).max(3.0);
    let seconds = now_ms as f64 / 1000.0;
    let amount = libm::sin(FRAC_PI_2 * libm::cos(TAU * seconds / period)) / 2.0 + 0.5;
    (amount * overflow) as i32
}

fn text_top(area: GuiRect) -> i32 {
    let top = i64::from(area.y);
    let bottom = top + i64::from(area.height);
    saturate::saturate((top + bottom - i64::from(LINE_HEIGHT)) / 2 + 1)
}
