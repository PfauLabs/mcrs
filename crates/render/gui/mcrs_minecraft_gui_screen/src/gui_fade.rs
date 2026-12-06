use bevy_ecs::prelude::*;

#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct GuiFade(u32);

impl GuiFade {
    pub const OPAQUE: Self = Self(255);

    #[must_use]
    pub const fn new(alpha: u32) -> Self {
        Self(alpha)
    }

    #[must_use]
    pub const fn alpha(self) -> u32 {
        self.0
    }
}

impl Default for GuiFade {
    fn default() -> Self {
        Self::OPAQUE
    }
}
