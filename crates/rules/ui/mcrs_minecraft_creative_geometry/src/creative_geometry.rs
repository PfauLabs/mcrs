use mcrs_minecraft_gui_geometry::GuiPoint;
use mcrs_minecraft_gui_geometry::GuiRect;
use mcrs_minecraft_resource::ResourceLocation;

use crate::CreativeHit;
use crate::CreativeTab;
use crate::CreativeTabKind;
use crate::CreativeTabPicture;
use crate::VisibleTabs;
use crate::creative_hit::GRID_COLUMNS;
use crate::creative_hit::GRID_SLOTS;
use crate::creative_hit::HEAD_MENU_INDEX;
use crate::creative_hit::INVENTORY_END;
use crate::creative_scroll::SCROLL_BAR;
use crate::creative_scroll::SCROLLER;
use crate::creative_scroll::SCROLLER_DISABLED;
use crate::creative_tab_entry::PITCH;
use crate::creative_tab_kind::WINDOW_HEIGHT;
use crate::creative_tab_kind::WINDOW_WIDTH;
use crate::creative_tabs::CREATIVE_TABS;

const ENTRY_SIZE: i32 = 16;
const SEARCH_BOX: GuiRect = GuiRect::new(82, 6, 80, 9);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CreativeGeometry {
    window: GuiPoint,
    selected: CreativeTab,
    visible: VisibleTabs,
}

impl CreativeGeometry {
    pub const TITLE: GuiPoint = GuiPoint::new(8, 6);

    #[must_use]
    pub const fn new(
        screen_width: i32,
        screen_height: i32,
        selected: CreativeTab,
        visible: VisibleTabs,
    ) -> Self {
        Self {
            window: GuiPoint::new(
                screen_width.saturating_sub(WINDOW_WIDTH).div_euclid(2),
                screen_height.saturating_sub(WINDOW_HEIGHT).div_euclid(2),
            ),
            selected,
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

    pub fn tabs(&self) -> impl Iterator<Item = CreativeTabPicture> + use<> {
        let geometry = *self;
        let Self {
            selected, visible, ..
        } = geometry;
        CreativeTab::all()
            .filter(move |tab| visible.contains(*tab))
            .map(move |index| {
                let tab = index.entry();
                let x = geometry.tab_x(index);
                CreativeTabPicture {
                    tab: index,
                    area: tab.sprite_rect(x),
                    sprite: if index == selected {
                        tab.selected_sprite()
                    } else {
                        tab.unselected_sprite()
                    },
                    icon: tab.icon_position(x),
                }
            })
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

    fn tab_x(&self, tab: CreativeTab) -> i32 {
        let entry = tab.entry();
        let in_group =
            |other: &CreativeTab| entry.same_group(other.entry()) && self.visible.contains(*other);
        let before = CreativeTab::all()
            .take_while(|other| *other != tab)
            .filter(in_group)
            .count();
        let place = i32::try_from(before).unwrap_or(0);
        if entry.is_right() {
            let count = i32::try_from(CreativeTab::all().filter(in_group).count()).unwrap_or(0);
            WINDOW_WIDTH + 1 - PITCH * count + PITCH * place
        } else {
            PITCH * place
        }
    }

    fn tab_at(&self, local: GuiPoint) -> Option<CreativeTab> {
        CreativeTab::all().find(|tab| {
            self.visible.contains(*tab)
                && tab
                    .entry()
                    .sprite_rect(self.tab_x(*tab))
                    .contains_point(local)
        })
    }
}

fn in_entry(corner: GuiPoint, local: GuiPoint) -> bool {
    GuiRect::new(corner.x, corner.y, ENTRY_SIZE, ENTRY_SIZE).contains_point(local)
}
