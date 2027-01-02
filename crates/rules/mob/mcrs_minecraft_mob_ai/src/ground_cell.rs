#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GroundCell {
    pub flags: CellFlags,
    pub malus: f32,
    pub walk_value: f32,
}

bitflags::bitflags! {
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct CellFlags: u8 {
        const STABLE_FLOOR = 1;
        const LEGACY_SOLID = 1 << 1;
        const WATER = 1 << 2;
        const NO_COLLISION = 1 << 3;
    }
}
