use mcrs_minecraft_engine_inventory_menu::MenuParts;
use mcrs_minecraft_engine_slots::SlotRef;
use mcrs_minecraft_inventory_menu::MenuLayout;

#[derive(Clone, Copy, Debug)]
pub struct MenuSlots<'menu> {
    pub layout: &'menu MenuLayout,
    pub parts: &'menu MenuParts,
}

impl MenuSlots<'_> {
    #[must_use]
    pub fn slot(&self, index: u16) -> Option<SlotRef> {
        self.parts.slot(self.layout.entry(index)?)
    }

    pub fn entries_of(&self, slot: SlotRef) -> impl Iterator<Item = u16> + '_ {
        self.layout
            .indices()
            .filter(move |&index| self.slot(index) == Some(slot))
    }
}
