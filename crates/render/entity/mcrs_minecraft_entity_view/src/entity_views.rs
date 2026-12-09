use bevy::prelude::*;

use mcrs_minecraft_entity_library::{CULL_VIEWS_SHIFT, VIEW_FIGURE, VIEW_WORLD};

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct EntityViews(pub u8);

impl EntityViews {
    pub const WORLD: Self = Self(VIEW_WORLD);
    pub const FIGURE: Self = Self(VIEW_FIGURE);

    #[must_use]
    pub const fn cull_flags(self) -> u16 {
        (self.0 as u16) << CULL_VIEWS_SHIFT
    }

    #[must_use]
    pub const fn frame_bit(self) -> u32 {
        self.0 as u32
    }
}
