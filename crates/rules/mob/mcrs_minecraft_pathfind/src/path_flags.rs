#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PathFlags(u8);

impl Default for PathFlags {
    fn default() -> Self {
        Self::PASS_DOORS
    }
}
impl PathFlags {
    pub const CLOSED_DOORS: Self = Self(1);
    pub const PASS_DOORS: Self = Self(2);
    pub const WATER_SURFACE: Self = Self(4);
    pub const WALK_OVER_FENCES: Self = Self(8);
    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
    #[must_use]
    pub const fn without(self, other: Self) -> Self {
        Self(self.0 & !other.0)
    }
    #[must_use]
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}
