use mcrs_minecraft_engine_inventory_menu::MenuParts;
use mcrs_minecraft_engine_slots::SlotRef;
use mcrs_minecraft_inventory_menu::MenuLayout;

#[derive(Clone, Copy, Debug)]
pub struct MenuSlots<'menu> {
    pub layout: &'menu MenuLayout,
    pub parts: &'menu MenuParts,
}

impl MenuSlots<'_> {
    pub(crate) fn len(&self) -> u16 {
        self.layout.len()
    }

    #[must_use]
    pub fn slot(&self, index: u16) -> Option<SlotRef> {
        self.parts.slot(self.layout.entry(index)?)
    }
}
