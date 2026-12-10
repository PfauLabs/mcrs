use mcrs_minecraft_gui_geometry::GuiPoint;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_menu_geometry::{CreativeGeometry, CreativeHit, CreativeTabKind};

use crate::creative_screen_state::CreativeScreenState;
use crate::creative_tab_content::CreativeTabContent;
use mcrs_minecraft_gui_container::hover::GridStacks;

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

    pub(crate) fn hit(self, width: i32, height: i32, pointer: GuiPoint) -> CreativeHit {
        CreativeGeometry::new(
            width,
            height,
            self.state.selected(),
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
