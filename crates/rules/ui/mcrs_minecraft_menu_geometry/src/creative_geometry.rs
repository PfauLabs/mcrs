use mcrs_minecraft_client_widget::GuiPoint;
use mcrs_minecraft_client_widget::GuiRect;
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_resource::rl;

use crate::CreativeBackground;
use crate::CreativeHit;
use crate::CreativeTab;
use crate::CreativeTabIndex;
use crate::CreativeTabKind;
use crate::VisibleTabs;
use crate::creative_hit::GRID_COLUMNS;
use crate::creative_hit::GRID_SLOTS;
use crate::creative_hit::HEAD_MENU_INDEX;
use crate::creative_hit::INVENTORY_END;

const ENTRY_SIZE: i32 = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CreativeGeometry;

impl CreativeGeometry {
    pub const TITLE: GuiPoint = GuiPoint::new(8, 6);
    pub const SEARCH_BOX: GuiRect = GuiRect::new(82, 6, 80, 9);
    pub const SCROLL_BAR: GuiRect = GuiRect::new(175, 18, 14, 112);
    pub const SCROLLER: ResourceLocation<'static> =
        rl!("minecraft:container/creative_inventory/scroller");
    pub const SCROLLER_DISABLED: ResourceLocation<'static> =
        rl!("minecraft:container/creative_inventory/scroller_disabled");

    #[must_use]
    pub const fn window(screen_width: i32, screen_height: i32) -> GuiPoint {
        GuiPoint::new(
            screen_width
                .saturating_sub(CreativeBackground::WIDTH)
                .div_euclid(2),
            screen_height
                .saturating_sub(CreativeBackground::HEIGHT)
                .div_euclid(2),
        )
    }

    pub fn slots(kind: CreativeTabKind) -> impl Iterator<Item = CreativeHit> {
        let (inventory, grid, hotbar) = if kind == CreativeTabKind::SurvivalInventory {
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
    pub fn hit(
        window: GuiPoint,
        pointer: GuiPoint,
        selected: CreativeTabKind,
        visible: VisibleTabs,
    ) -> CreativeHit {
        let local = local(window, pointer);
        if let Some(index) = tab_at(local, visible, CreativeTab::click_rect) {
            return CreativeHit::Tab(index);
        }
        if !GuiRect::new(0, 0, CreativeBackground::WIDTH, CreativeBackground::HEIGHT)
            .contains_point(local)
        {
            return CreativeHit::Outside;
        }
        match selected {
            CreativeTabKind::Search if Self::SEARCH_BOX.contains_point(local) => {
                CreativeHit::SearchBox
            }
            CreativeTabKind::Items
            | CreativeTabKind::SavedHotbars
            | CreativeTabKind::Search
            | CreativeTabKind::SurvivalInventory => content_hit(local, selected),
        }
    }

    #[must_use]
    pub fn tab_under(
        window: GuiPoint,
        pointer: GuiPoint,
        visible: VisibleTabs,
    ) -> Option<CreativeTabIndex> {
        tab_at(local(window, pointer), visible, CreativeTab::hover_rect)
    }
}

fn local(window: GuiPoint, pointer: GuiPoint) -> GuiPoint {
    GuiPoint::new(
        pointer.x.saturating_sub(window.x),
        pointer.y.saturating_sub(window.y),
    )
}

fn tab_at(
    local: GuiPoint,
    visible: VisibleTabs,
    area: fn(&CreativeTab) -> GuiRect,
) -> Option<CreativeTabIndex> {
    CreativeTabIndex::all()
        .find(|tab| visible.contains(*tab) && area(tab.tab()).contains_point(local))
}

fn in_entry(corner: GuiPoint, local: GuiPoint) -> bool {
    GuiRect::new(corner.x, corner.y, ENTRY_SIZE, ENTRY_SIZE).contains_point(local)
}

fn content_hit(local: GuiPoint, selected: CreativeTabKind) -> CreativeHit {
    if let Some(slot) = CreativeGeometry::slots(selected)
        .find(|slot| slot.corner().is_some_and(|corner| in_entry(corner, local)))
    {
        return slot;
    }
    match selected {
        CreativeTabKind::SurvivalInventory
            if CreativeHit::DestroySlot
                .corner()
                .is_some_and(|corner| in_entry(corner, local)) =>
        {
            CreativeHit::DestroySlot
        }
        CreativeTabKind::SurvivalInventory => CreativeHit::Empty,
        CreativeTabKind::Items | CreativeTabKind::SavedHotbars | CreativeTabKind::Search
            if CreativeGeometry::SCROLL_BAR.contains_point(local) =>
        {
            CreativeHit::ScrollBar
        }
        CreativeTabKind::Items | CreativeTabKind::SavedHotbars | CreativeTabKind::Search => {
            CreativeHit::Empty
        }
    }
}
