#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GroundCell {
    pub flags: CellFlags,
    pub malus: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct CellFlags(u8);

impl CellFlags {
    pub const NONE: Self = Self(0);
    pub const STABLE_FLOOR: Self = Self(1);
    pub const LEGACY_SOLID: Self = Self(1 << 1);
    pub const WATER: Self = Self(1 << 2);
    pub const NO_COLLISION: Self = Self(1 << 3);
    pub const GRASS_FLOOR: Self = Self(1 << 4);
    pub const MYCELIUM_FLOOR: Self = Self(1 << 5);

    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    #[must_use]
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}
