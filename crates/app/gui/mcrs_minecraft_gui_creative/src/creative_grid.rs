use mcrs_minecraft_container_click::Clicked;
use mcrs_minecraft_container_gesture::TargetEntry;
use mcrs_minecraft_creative_geometry::{CreativeGeometry, CreativeHit, CreativeTabKind};
use mcrs_minecraft_gui_container::hover::{Hover, ScreenArea, ScreenHover, ScreenTarget};
use mcrs_minecraft_gui_geometry::GuiPoint;
use mcrs_minecraft_inventory_input::CreativeArea;
use mcrs_minecraft_item_stack::ItemStack;

use crate::creative_screen_state::CreativeScreenState;
use crate::creative_tab_content::CreativeTabContent;
use mcrs_minecraft_gui_container::hover::GridStacks;

const DESTROY_SLOT_ENTRY: u16 = 46;

#[derive(Clone, Copy)]
pub(crate) struct CreativeGrid<'a> {
    pub(crate) state: &'a CreativeScreenState,
    pub(crate) content: &'a CreativeTabContent,
}

impl GridStacks for CreativeGrid<'_> {
    fn stack(&self, slot: u16) -> Option<&ItemStack> {
        CreativeGrid::stack(*self, slot)
    }
}

impl<'a> CreativeGrid<'a> {
    pub(crate) fn stack(self, slot: u16) -> Option<&'a ItemStack> {
        self.state.grid_stack(slot, self.content)
    }

    pub(crate) fn menu_area(self) -> CreativeArea {
        match self.state.selected().kind() {
            CreativeTabKind::SurvivalInventory => CreativeArea::Inventory,
            CreativeTabKind::Items | CreativeTabKind::SavedHotbars | CreativeTabKind::Search => {
                CreativeArea::Hotbar
            }
        }
    }

    pub(crate) fn hit(self, width: i32, height: i32, pointer: GuiPoint) -> CreativeHit {
        CreativeGeometry::new(
            width,
            height,
            self.state.selected(),
            self.state.page(),
            self.content.visible_tabs(),
        )
        .hit(pointer)
    }

    pub(crate) fn searches(self) -> bool {
        self.state.selected().kind() == CreativeTabKind::Search
    }

    pub(crate) fn can_scroll(self) -> bool {
        self.state.can_scroll()
    }
}

pub(crate) fn creative_hover(hit: CreativeHit) -> Hover<CreativeHit> {
    let target = match hit {
        CreativeHit::GridSlot(slot) => Some(ScreenTarget {
            clicked: Clicked::Entry(slot),
            area: ScreenArea::Grid(slot),
        }),
        CreativeHit::DestroySlot => Some(ScreenTarget {
            clicked: Clicked::Entry(DESTROY_SLOT_ENTRY),
            area: ScreenArea::Destroy,
        }),
        CreativeHit::Outside => Some(ScreenTarget {
            clicked: Clicked::Outside,
            area: ScreenArea::Inventory,
        }),
        CreativeHit::HotbarSlot(_) => Some(ScreenTarget {
            clicked: hit.menu_index().map_or(Clicked::Nowhere, Clicked::Entry),
            area: ScreenArea::Hotbar,
        }),
        CreativeHit::InventoryEntry(_) => Some(ScreenTarget {
            clicked: hit.menu_index().map_or(Clicked::Nowhere, Clicked::Entry),
            area: ScreenArea::Inventory,
        }),
        CreativeHit::Tab(_)
        | CreativeHit::ScrollBar
        | CreativeHit::SearchBox
        | CreativeHit::PrevPage
        | CreativeHit::NextPage
        | CreativeHit::Empty => None,
    };
    Hover::Screen(ScreenHover {
        part: hit,
        target,
        entry: match hit {
            CreativeHit::GridSlot(slot) => Some(TargetEntry::Grid(slot)),
            CreativeHit::DestroySlot => Some(TargetEntry::Destroy),
            _ => hit.menu_index().map(TargetEntry::Menu),
        },
        takes_left_press: matches!(
            hit,
            CreativeHit::Tab(_)
                | CreativeHit::ScrollBar
                | CreativeHit::PrevPage
                | CreativeHit::NextPage
        ),
        permits_drag: !matches!(hit, CreativeHit::GridSlot(_) | CreativeHit::DestroySlot),
    })
}

pub(crate) fn creative_part(hover: Hover<CreativeHit>) -> Option<CreativeHit> {
    match hover {
        Hover::Screen(screen) => Some(screen.part),
        Hover::RecipeBookButton | Hover::Menu(_) => None,
    }
}
