use bevy_ecs::entity::Entity;
use mcrs_minecraft_inventory_click::Menu;
use mcrs_minecraft_inventory_click::Slots;
use mcrs_minecraft_inventory_drag::DragEntry;
use mcrs_minecraft_inventory_drag::DragKind;
use mcrs_minecraft_inventory_drag::DragSplit;

use crate::click_menu::ClickMenu;

pub struct MenuTargetView<'w>(pub(crate) ClickMenu<'w>);

impl MenuTargetView<'_> {
    #[must_use]
    pub fn joins_drag(&self, index: u16) -> Option<DragEntry> {
        mcrs_minecraft_inventory_click::joins_drag(&self.0, &self.0.slots, index)
    }

    #[must_use]
    pub fn stays_in_drag(&self, index: u16) -> Option<DragEntry> {
        mcrs_minecraft_inventory_click::stays_in_drag(&self.0, &self.0.slots, index)
    }

    #[must_use]
    pub fn drag_split(&self, kind: DragKind, size: u32) -> Option<DragSplit> {
        let carried = self.0.slots.load(self.0.slots.cursor())?.stack?;
        Some(DragSplit::from_carried(kind, &carried, size))
    }

    #[must_use]
    pub fn permits_pick_up_all(&self, index: u16) -> bool {
        self.0.permits_pick_up_all(index)
    }

    #[must_use]
    pub fn entry_count(&self) -> u16 {
        self.0.entry_count()
    }

    #[must_use]
    pub fn shift_double_click_moves(
        &self,
        target: u16,
        index: u16,
        alike: impl FnOnce(Entity) -> bool,
    ) -> bool {
        mcrs_minecraft_inventory_click::shift_double_click_moves(
            &self.0,
            &self.0.slots,
            target,
            index,
            |stack| alike(stack.entity),
        )
    }
}
