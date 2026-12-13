use bevy_ecs::component::Component;
use mcrs_minecraft_inventory_drag::entry_bit;

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MenuButtons {
    bits: u128,
}

impl MenuButtons {
    #[must_use]
    pub fn with(self, entry: u16) -> Self {
        Self {
            bits: self.bits | entry_bit(entry),
        }
    }

    #[must_use]
    pub fn contains(&self, entry: u16) -> bool {
        self.bits & entry_bit(entry) != 0
    }
}
