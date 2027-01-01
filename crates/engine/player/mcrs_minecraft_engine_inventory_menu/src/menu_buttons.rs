use bevy_ecs::component::Component;
use mcrs_minecraft_inventory_drag::EntrySet;

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MenuButtons {
    bits: EntrySet,
}

impl MenuButtons {
    #[must_use]
    pub fn with(self, entry: u16) -> Self {
        let mut bits = self.bits;
        bits.insert(entry);
        Self { bits }
    }

    #[must_use]
    pub fn contains(&self, entry: u16) -> bool {
        self.bits.contains(entry)
    }
}
