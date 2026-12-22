#[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Default)]
pub struct LightLevel(u8);

impl LightLevel {
    pub const ZERO: Self = Self(0);
    pub const MAX: Self = Self(15);

    pub const fn new(value: u8) -> Self {
        Self(if value > 15 { 15 } else { value })
    }

    pub const fn get(self) -> u8 {
        self.0
    }

    pub const fn is_zero(self) -> bool {
        self.0 == 0
    }

    pub const fn saturating_sub(self, amount: u8) -> Self {
        Self(self.0.saturating_sub(amount))
    }

    pub fn brightness(block: Self, sky: Self, sky_darken: u8) -> Self {
        block.max(sky.saturating_sub(sky_darken))
    }
}
