use bevy_ecs::component::Component;
use mcrs_minecraft_numeric::bit_u128;

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MenuButtons {
    bits: u128,
}

impl MenuButtons {
    #[must_use]
    pub fn with(self, entry: u16) -> Self {
        Self {
            bits: self.bits | bit_u128(entry),
        }
    }

    #[must_use]
    pub fn contains(&self, entry: u16) -> bool {
        self.bits & bit_u128(entry) != 0
    }
}
