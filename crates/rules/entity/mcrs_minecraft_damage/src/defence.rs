#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[non_exhaustive]
pub struct Defence {
    pub armor: f32,
    pub toughness: f32,
    pub resistance: Option<u8>,
    pub enchantment_protection: f32,
}

impl Defence {
    #[must_use]
    pub const fn new(armor: f32, toughness: f32, resistance: Option<u8>) -> Self {
        Self {
            armor,
            toughness,
            resistance,
            enchantment_protection: 0.0,
        }
    }
}
