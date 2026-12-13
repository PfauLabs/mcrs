use std::num::NonZeroU32;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TileGrid {
    pub x: NonZeroU32,
    pub y: NonZeroU32,
    pub z: NonZeroU32,
}
