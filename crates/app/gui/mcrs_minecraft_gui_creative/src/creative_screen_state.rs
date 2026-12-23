use crate::creative_tab_content::CreativeTabContent;
use bevy::math::IRect;
use bevy::math::IVec2;
use bevy::prelude::Resource;
use mcrs_minecraft_creative_content::SearchQuery;
use mcrs_minecraft_creative_geometry::CreativeGeometry;
use mcrs_minecraft_creative_geometry::CreativeScroll;
use mcrs_minecraft_creative_geometry::CreativeTab;
use mcrs_minecraft_creative_geometry::CreativeTabKind;
use mcrs_minecraft_creative_geometry::CreativeThumb;
use mcrs_minecraft_edit_box::EditBox;
use mcrs_minecraft_edit_box::EditBoxFrame;
use mcrs_minecraft_edit_box::EditBoxLook;
use mcrs_minecraft_edit_box::EditBoxPart;
use mcrs_minecraft_edit_box::LengthUnit;
use mcrs_minecraft_font::Span;
use mcrs_minecraft_gui_scene::GuiSize;
use mcrs_minecraft_gui_screen::FigurePlacement;
use mcrs_minecraft_item_stack::ItemStack;

const SEARCH_MAX_LENGTH: usize = 50;

pub(crate) const CREATIVE_FIGURE: FigurePlacement = FigurePlacement {
    rect: IRect {
        min: IVec2::new(73, 6),
        max: IVec2::new(105, 49),
    },
    units_per_block: 20.0,
};

#[must_use]
pub(crate) fn creative_figure(kind: CreativeTabKind) -> Option<FigurePlacement> {
    (kind == CreativeTabKind::SurvivalInventory).then_some(CREATIVE_FIGURE)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SearchReset {
    Clear,
    Keep,
}

#[derive(Resource, Clone, Debug)]
pub struct CreativeScreenState {
    selected: CreativeTab,
    page: usize,
    scroll: CreativeScroll,
    search: EditBox,
    searched: String,
    result: Vec<usize>,
}

impl Default for CreativeScreenState {
    fn default() -> Self {
        let mut search = EditBox::new(EditBoxLook::CreativeSearch);
        search.set_max_length(SEARCH_MAX_LENGTH, LengthUnit::CodeUnits);
        search.focus(0);
        Self {
            selected: CreativeTab::FIRST,
            page: 0,
            scroll: CreativeScroll::top(CreativeTab::FIRST.kind(), 0),
            search,
            searched: String::new(),
            result: Vec::new(),
        }
    }
}

impl CreativeScreenState {
    pub fn open(&mut self, content: &CreativeTabContent) {
        let tab = if content.visible_tabs().contains(self.selected) {
            self.selected
        } else {
            CreativeTab::FIRST
        };
        self.search.set("");
        self.match_search(content);
        self.apply_selection(tab, SearchReset::Keep, content);
    }

    pub fn focus_search(&mut self, now_ms: u64) {
        self.search.focus(now_ms);
    }

    pub fn select(&mut self, tab: CreativeTab, content: &CreativeTabContent) {
        if !content.visible_tabs().contains(tab) {
            return;
        }
        let reset = if tab == self.selected && self.selected().kind() == CreativeTabKind::Search {
            SearchReset::Keep
        } else {
            SearchReset::Clear
        };
        self.apply_selection(tab, reset, content);
    }

    pub fn wheel(&mut self, vertical: f64) {
        self.scroll.wheel(vertical);
    }

    pub fn drag_scroll(&mut self, top: i32, mouse_y: f64) {
        self.scroll.drag(top, mouse_y);
    }

    pub fn edit_search(&mut self, content: &CreativeTabContent, edit: impl FnOnce(&mut EditBox)) {
        edit(&mut self.search);
        if self.search.text() != self.searched {
            self.match_search(content);
            self.scroll_to_top(content);
        }
    }

    pub fn content_changed(&mut self, content: &CreativeTabContent) {
        self.match_search(content);
        if !content.visible_tabs().contains(self.selected)
            || (self.selected().kind() == CreativeTabKind::Items
                && content.tab_list(self.selected).is_empty())
        {
            self.apply_selection(CreativeTab::FIRST, SearchReset::Clear, content);
            return;
        }
        self.sync_page(content);
        let content_len = self.content(content).len();
        self.scroll.change_content(content_len);
    }

    #[must_use]
    pub fn selected(&self) -> CreativeTab {
        self.selected
    }

    #[must_use]
    pub fn page(&self) -> usize {
        self.page
    }

    pub fn prev_page(&mut self, content: &CreativeTabContent) {
        self.set_page(self.page.saturating_sub(1), content);
    }

    pub fn next_page(&mut self, content: &CreativeTabContent) {
        self.set_page(self.page.saturating_add(1), content);
    }

    #[must_use]
    pub fn geometry<'a>(
        &self,
        size: GuiSize,
        content: &'a CreativeTabContent,
    ) -> CreativeGeometry<'a> {
        CreativeGeometry::new(
            size.width,
            size.height,
            self.selected,
            self.page,
            content.visible_tabs(),
        )
    }

    #[must_use]
    pub fn scroll(&self) -> f64 {
        self.scroll.fraction()
    }

    #[must_use]
    pub fn search_text(&self) -> &str {
        self.search.text()
    }

    #[must_use]
    pub fn next_blink_ms(&self, now_ms: u64) -> Option<u64> {
        self.search.next_blink_ms(now_ms)
    }

    pub(crate) fn draw_search<'a>(
        &'a self,
        frame: EditBoxFrame<'a, &'a [Span]>,
        width: &impl Fn(&str) -> i32,
        out: &mut impl FnMut(EditBoxPart<'a, &'a [Span]>),
    ) {
        self.search.draw(frame, width, out);
    }

    #[must_use]
    pub fn content<'a>(&'a self, content: &'a CreativeTabContent) -> CreativeTabView<'a> {
        match self.selected().kind() {
            CreativeTabKind::Items => CreativeTabView::Stacks(content.tab_list(self.selected)),
            CreativeTabKind::Search => CreativeTabView::Search {
                content,
                result: &self.result,
            },
            CreativeTabKind::SavedHotbars | CreativeTabKind::SurvivalInventory => {
                CreativeTabView::Stacks(&[])
            }
        }
    }

    #[must_use]
    pub fn can_scroll(&self) -> bool {
        self.scroll.can_scroll()
    }

    #[must_use]
    pub(crate) fn thumb(&self) -> Option<CreativeThumb> {
        self.scroll.thumb()
    }

    #[must_use]
    pub fn grid_stack<'a>(
        &'a self,
        slot: u16,
        content: &'a CreativeTabContent,
    ) -> Option<&'a ItemStack> {
        let index = self.scroll.content_index(slot)?;
        self.content(content).get(index)
    }

    #[must_use]
    pub fn grid_search_entry(&self, slot: u16) -> Option<usize> {
        if self.selected().kind() != CreativeTabKind::Search {
            return None;
        }
        let index = self.scroll.content_index(slot)?;
        self.result.get(index).copied()
    }

    fn apply_selection(
        &mut self,
        tab: CreativeTab,
        reset: SearchReset,
        content: &CreativeTabContent,
    ) {
        self.selected = tab;
        self.sync_page(content);
        if reset == SearchReset::Clear {
            self.search.set("");
        }
        if self.search.text() != self.searched {
            self.match_search(content);
        }
        self.scroll_to_top(content);
    }

    fn set_page(&mut self, page: usize, content: &CreativeTabContent) {
        let visible = content.visible_tabs();
        let target = page.min(visible.page_count().saturating_sub(1));
        if target == self.page {
            return;
        }
        self.page = target;
        if !visible.is_shown_on_page(self.selected, self.page)
            && let Some(tab) = visible.first_tab_on_page(self.page)
        {
            self.apply_selection(tab, SearchReset::Clear, content);
        }
    }

    fn sync_page(&mut self, content: &CreativeTabContent) {
        let visible = content.visible_tabs();
        if !visible.contains(self.selected) {
            self.page = 0;
            return;
        }
        self.page = match visible.page_of(self.selected) {
            Some(tab_page) => tab_page,
            None => self.page.min(visible.page_count().saturating_sub(1)),
        };
    }

    fn scroll_to_top(&mut self, content: &CreativeTabContent) {
        self.scroll = CreativeScroll::top(self.selected().kind(), self.content(content).len());
    }

    fn match_search(&mut self, content: &CreativeTabContent) {
        self.searched.clear();
        self.searched.push_str(self.search.text());
        let query = SearchQuery::new(&self.searched);
        self.result.clear();
        self.result.extend(content.search_hits(&query));
    }
}

#[derive(Clone, Copy, Debug)]
pub enum CreativeTabView<'a> {
    Stacks(&'a [ItemStack]),
    Search {
        content: &'a CreativeTabContent,
        result: &'a [usize],
    },
}

impl<'a> CreativeTabView<'a> {
    #[must_use]
    pub fn len(&self) -> usize {
        match self {
            Self::Stacks(stacks) => stacks.len(),
            Self::Search { result, .. } => result.len(),
        }
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    #[must_use]
    pub fn get(&self, index: usize) -> Option<&'a ItemStack> {
        match self {
            Self::Stacks(stacks) => stacks.get(index),
            Self::Search { content, result } => content.search_stack(*result.get(index)?),
        }
    }
}
