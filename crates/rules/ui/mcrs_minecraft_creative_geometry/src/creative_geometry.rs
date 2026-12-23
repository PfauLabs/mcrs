use crate::creative_hit::{GRID_COLUMNS, GRID_SLOTS, HEAD_MENU_INDEX, INVENTORY_END};
use crate::creative_scroll::{SCROLL_BAR, SCROLLER, SCROLLER_DISABLED};
use crate::creative_tab_entry::{
    CreativeTabRow, PITCH, TabState, icon_position, sprite_rect, tab_sprite,
};
use crate::creative_tab_kind::{WINDOW_HEIGHT, WINDOW_WIDTH};
use crate::creative_tabs::CREATIVE_TABS;
use crate::visible_tabs::{LEFT_TABS_PER_PAGE, LEFT_TABS_PER_ROW};
use crate::{CreativeHit, CreativeTab, CreativeTabKind, VisibleTabs};
use mcrs_minecraft_gui_geometry::{GuiPoint, GuiRect};
use mcrs_minecraft_resource::ResourceLocation;

const ENTRY_SIZE: i32 = 16;
const SEARCH_BOX: GuiRect = GuiRect::new(82, 6, 80, 9);
const PREV_PAGE_BUTTON: GuiRect = GuiRect::new(0, -50, 20, 20);
const NEXT_PAGE_BUTTON: GuiRect = GuiRect::new(WINDOW_WIDTH - 20, -50, 20, 20);
const PAGE_LABEL_TOP_CENTER: GuiPoint = GuiPoint::new(WINDOW_WIDTH / 2, -44);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CreativePageControls {
    pub page: usize,
    pub page_count: usize,
    pub prev_button: GuiRect,
    pub next_button: GuiRect,
    pub label_top_center: GuiPoint,
}

impl CreativePageControls {
    #[must_use]
    pub const fn can_prev(self) -> bool {
        self.page > 0
    }

    #[must_use]
    pub const fn can_next(self) -> bool {
        self.page.saturating_add(1) < self.page_count
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CreativeGeometry<'a> {
    window: GuiPoint,
    selected: CreativeTab,
    page: usize,
    visible: &'a VisibleTabs,
}

impl<'a> CreativeGeometry<'a> {
    pub const TITLE: GuiPoint = GuiPoint::new(8, 6);

    #[must_use]
    pub fn new(
        screen_width: i32,
        screen_height: i32,
        selected: CreativeTab,
        page: usize,
        visible: &'a VisibleTabs,
    ) -> Self {
        let clamped_page = page.min(visible.page_count().saturating_sub(1));
        Self {
            window: GuiPoint::new(
                screen_width.saturating_sub(WINDOW_WIDTH) >> 1,
                screen_height.saturating_sub(WINDOW_HEIGHT) >> 1,
            ),
            selected,
            page: clamped_page,
            visible,
        }
    }

    pub fn sprites() -> impl Iterator<Item = ResourceLocation<'static>> {
        CREATIVE_TABS
            .into_iter()
            .flat_map(|tab| [tab.selected_sprite(), tab.unselected_sprite()])
            .chain([SCROLLER, SCROLLER_DISABLED])
    }

    #[must_use]
    pub const fn window(&self) -> GuiPoint {
        self.window
    }

    #[must_use]
    pub const fn search_box(&self) -> GuiRect {
        GuiRect::new(
            self.window.x.saturating_add(SEARCH_BOX.x),
            self.window.y.saturating_add(SEARCH_BOX.y),
            SEARCH_BOX.width,
            SEARCH_BOX.height,
        )
    }

    #[must_use]
    pub fn page_controls(&self) -> Option<CreativePageControls> {
        let page_count = self.visible.page_count();
        if page_count <= 1 {
            return None;
        }
        Some(CreativePageControls {
            page: self.page,
            page_count,
            prev_button: PREV_PAGE_BUTTON,
            next_button: NEXT_PAGE_BUTTON,
            label_top_center: PAGE_LABEL_TOP_CENTER,
        })
    }

    pub fn tabs(&self) -> impl Iterator<Item = CreativeTabPicture> + use<'a> {
        let geometry = *self;
        let show_vanilla_left = geometry.page == 0 && geometry.visible.has_vanilla_left();
        let extra_slice = if show_vanilla_left {
            &[]
        } else {
            let extra_page = geometry.page - usize::from(geometry.visible.has_vanilla_left());
            let start = extra_page.saturating_mul(LEFT_TABS_PER_PAGE);
            let all_extra = geometry.visible.extra_tabs();
            let end = start
                .saturating_add(LEFT_TABS_PER_PAGE)
                .min(all_extra.len());
            all_extra.get(start..end).unwrap_or_default()
        };
        let top_extra_end = LEFT_TABS_PER_ROW.min(extra_slice.len());
        let top_extra = extra_slice.get(..top_extra_end).unwrap_or_default();
        let bottom_extra = extra_slice.get(top_extra_end..).unwrap_or_default();

        let top_left = left_group(geometry, CreativeTabRow::Top, show_vanilla_left, top_extra);
        let top_right = right_group(geometry, CreativeTabRow::Top);
        let bottom_left = left_group(
            geometry,
            CreativeTabRow::Bottom,
            show_vanilla_left,
            bottom_extra,
        );
        let bottom_right = right_group(geometry, CreativeTabRow::Bottom);

        top_left
            .into_iter()
            .flatten()
            .chain(top_right.into_iter().flatten())
            .chain(bottom_left.into_iter().flatten())
            .chain(bottom_right.into_iter().flatten())
    }

    pub fn slots(&self) -> impl Iterator<Item = CreativeHit> + use<> {
        let (inventory, grid, hotbar) = if self.kind() == CreativeTabKind::SurvivalInventory {
            (HEAD_MENU_INDEX..INVENTORY_END, 0..0, 0..0)
        } else {
            (0..0, 0..GRID_SLOTS, 0..GRID_COLUMNS)
        };
        inventory
            .map(CreativeHit::InventoryEntry)
            .chain(grid.map(CreativeHit::GridSlot))
            .chain(hotbar.map(CreativeHit::HotbarSlot))
    }

    #[must_use]
    pub fn hit(&self, pointer: GuiPoint) -> CreativeHit {
        let local = self.local(pointer);
        if let Some(index) = self.tab_at(local) {
            return CreativeHit::Tab(index);
        }
        if let Some(controls) = self.page_controls() {
            if controls.prev_button.contains_point(local) {
                return CreativeHit::PrevPage;
            }
            if controls.next_button.contains_point(local) {
                return CreativeHit::NextPage;
            }
        }
        if !GuiRect::new(0, 0, WINDOW_WIDTH, WINDOW_HEIGHT).contains_point(local) {
            return CreativeHit::Outside;
        }
        if self.kind() == CreativeTabKind::Search && SEARCH_BOX.contains_point(local) {
            return CreativeHit::SearchBox;
        }
        if let Some(slot) = self
            .slots()
            .find(|slot| slot.corner().is_some_and(|corner| in_entry(corner, local)))
        {
            return slot;
        }
        let fixed = if self.kind() == CreativeTabKind::SurvivalInventory {
            CreativeHit::DestroySlot
                .corner()
                .is_some_and(|corner| in_entry(corner, local))
                .then_some(CreativeHit::DestroySlot)
        } else {
            SCROLL_BAR
                .contains_point(local)
                .then_some(CreativeHit::ScrollBar)
        };
        fixed.unwrap_or(CreativeHit::Empty)
    }

    #[must_use]
    pub fn tab_under(&self, pointer: GuiPoint) -> Option<CreativeTab> {
        self.tab_at(self.local(pointer))
    }

    const fn kind(&self) -> CreativeTabKind {
        self.selected.kind()
    }

    const fn local(&self, pointer: GuiPoint) -> GuiPoint {
        GuiPoint::new(
            pointer.x.saturating_sub(self.window.x),
            pointer.y.saturating_sub(self.window.y),
        )
    }

    fn tab_at(&self, local: GuiPoint) -> Option<CreativeTab> {
        self.tabs()
            .find(|picture| picture.area.contains_point(local))
            .map(|picture| picture.tab)
    }
}

fn tab_picture(
    row: CreativeTabRow,
    column: u8,
    tab: CreativeTab,
    selected: CreativeTab,
    x: i32,
) -> CreativeTabPicture {
    let state = if tab == selected {
        TabState::Selected
    } else {
        TabState::Unselected
    };
    CreativeTabPicture {
        tab,
        area: sprite_rect(row, x),
        sprite: tab_sprite(row, column, state),
        icon: icon_position(row, x),
    }
}

fn left_group(
    geometry: CreativeGeometry<'_>,
    row: CreativeTabRow,
    show_vanilla_left: bool,
    extra: &[CreativeTab],
) -> [Option<CreativeTabPicture>; LEFT_TABS_PER_ROW] {
    let mut out = [None; LEFT_TABS_PER_ROW];
    let mut place = 0usize;
    if show_vanilla_left {
        for tab in CreativeTab::all() {
            let Some(entry) = tab.entry() else {
                continue;
            };
            if entry.row != row || entry.is_right() || !geometry.visible.contains(tab) {
                continue;
            }
            let x = PITCH * i32::try_from(place).unwrap_or(0);
            if let Some(slot) = out.get_mut(place) {
                *slot = Some(tab_picture(row, entry.column, tab, geometry.selected, x));
            }
            place += 1;
        }
    } else {
        for &tab in extra {
            if place >= LEFT_TABS_PER_ROW {
                break;
            }
            let column = u8::try_from(place).unwrap_or(0);
            let x = PITCH * i32::try_from(place).unwrap_or(0);
            if let Some(slot) = out.get_mut(place) {
                *slot = Some(tab_picture(row, column, tab, geometry.selected, x));
            }
            place += 1;
        }
    }
    out
}

fn right_group(
    geometry: CreativeGeometry<'_>,
    row: CreativeTabRow,
) -> [Option<CreativeTabPicture>; 2] {
    let mut found = [None; 2];
    let mut count = 0usize;
    for tab in CreativeTab::all() {
        let Some(entry) = tab.entry() else {
            continue;
        };
        if entry.row == row
            && entry.is_right()
            && geometry.visible.contains(tab)
            && let Some(slot) = found.get_mut(count)
        {
            *slot = Some((tab, entry.column));
            count += 1;
        }
    }
    let total = i32::try_from(count).unwrap_or(0);
    let mut out = [None; 2];
    for (place, slot_tab) in found.into_iter().take(count).enumerate() {
        let Some((tab, column)) = slot_tab else {
            continue;
        };
        let x = WINDOW_WIDTH + 1 - PITCH * total + PITCH * i32::try_from(place).unwrap_or(0);
        if let Some(slot) = out.get_mut(place) {
            *slot = Some(tab_picture(row, column, tab, geometry.selected, x));
        }
    }
    out
}

fn in_entry(corner: GuiPoint, local: GuiPoint) -> bool {
    GuiRect::new(corner.x, corner.y, ENTRY_SIZE, ENTRY_SIZE).contains_point(local)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct CreativeTabPicture {
    pub tab: CreativeTab,
    pub area: GuiRect,
    pub sprite: ResourceLocation<'static>,
    pub icon: GuiPoint,
}
