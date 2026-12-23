use alloc::vec::Vec;

use crate::CreativeTab;
use crate::CreativeTabKind;
use crate::creative_tab_entry::{CreativeTabAlignment, CreativeTabEntry};
use crate::creative_tabs::CREATIVE_TABS;

pub(crate) const LEFT_TABS_PER_PAGE: usize = 10;
pub(crate) const LEFT_TABS_PER_ROW: usize = 5;

const fn vanilla_left_mask() -> u16 {
    let mut mask = 0u16;
    let mut index = 0;
    let mut tabs: &[CreativeTabEntry] = &CREATIVE_TABS;
    while let [tab, rest @ ..] = tabs {
        if matches!(tab.alignment, CreativeTabAlignment::Left)
            && let Some(bit) = bit(index)
        {
            mask |= bit;
        }
        index += 1;
        tabs = rest;
    }
    mask
}

const VANILLA_LEFT_MASK: u16 = vanilla_left_mask();

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct VisibleTabs {
    vanilla: u16,
    extra: Vec<CreativeTab>,
}

impl VisibleTabs {
    pub const NONE: Self = Self {
        vanilla: 0,
        extra: Vec::new(),
    };

    #[must_use]
    pub const fn always() -> Self {
        let mut visible = Self::NONE;
        let mut index = 0;
        let mut tabs: &[CreativeTabEntry] = &CREATIVE_TABS;
        while let [tab, rest @ ..] = tabs {
            if !matches!(tab.kind, CreativeTabKind::Items)
                && let Some(bit) = bit(index)
            {
                visible.vanilla |= bit;
            }
            index += 1;
            tabs = rest;
        }
        visible
    }

    #[must_use]
    pub fn with(mut self, tab: CreativeTab) -> Self {
        if tab.index() < CreativeTab::COUNT {
            if let Some(bit) = bit(tab.index()) {
                self.vanilla |= bit;
            }
        } else if !self.extra.contains(&tab) {
            self.extra.push(tab);
        }
        self
    }

    #[must_use]
    pub fn contains(&self, tab: CreativeTab) -> bool {
        if tab.index() < CreativeTab::COUNT {
            bit(tab.index()).is_some_and(|bit| self.vanilla & bit != 0)
        } else {
            self.extra.contains(&tab)
        }
    }

    pub(crate) const fn has_vanilla_left(&self) -> bool {
        self.vanilla & VANILLA_LEFT_MASK != 0
    }

    pub(crate) fn extra_tabs(&self) -> &[CreativeTab] {
        &self.extra
    }

    #[must_use]
    pub fn page_count(&self) -> usize {
        let extra_pages = if self.extra.is_empty() {
            0
        } else {
            (self.extra.len() - 1) / LEFT_TABS_PER_PAGE + 1
        };
        match (self.has_vanilla_left(), extra_pages) {
            (true, n) => 1 + n,
            (false, 0) => 1,
            (false, n) => n,
        }
    }

    #[must_use]
    pub fn page_of(&self, tab: CreativeTab) -> Option<usize> {
        if !self.contains(tab) {
            return None;
        }
        if let Some(entry) = tab.entry() {
            return if entry.is_right() { None } else { Some(0) };
        }
        let pos = self.extra.iter().position(|other| *other == tab)?;
        Some(usize::from(self.has_vanilla_left()) + pos / LEFT_TABS_PER_PAGE)
    }

    #[must_use]
    pub fn is_shown_on_page(&self, tab: CreativeTab, page: usize) -> bool {
        if !self.contains(tab) || page >= self.page_count() {
            return false;
        }
        self.page_of(tab).is_none_or(|tab_page| tab_page == page)
    }

    #[must_use]
    pub fn first_tab_on_page(&self, page: usize) -> Option<CreativeTab> {
        if page >= self.page_count() {
            return None;
        }
        let found = if page == 0 && self.has_vanilla_left() {
            CreativeTab::all()
                .find(|tab| self.contains(*tab) && tab.entry().is_some_and(|e| !e.is_right()))
        } else {
            let extra_page = page - usize::from(self.has_vanilla_left());
            self.extra.get(extra_page * LEFT_TABS_PER_PAGE).copied()
        };
        found.or_else(|| {
            CreativeTab::all().find(|tab| {
                self.contains(*tab) && tab.entry().is_some_and(CreativeTabEntry::is_right)
            })
        })
    }
}

const fn bit(index: usize) -> Option<u16> {
    if index < u16::BITS as usize {
        Some(1u16 << index)
    } else {
        None
    }
}
