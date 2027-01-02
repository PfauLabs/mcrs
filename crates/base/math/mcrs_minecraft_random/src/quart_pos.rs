use mcrs_voxel::BlockPos;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct QuartPos {
    pub x: i32,
    pub y: i32,
    pub z: i32,
}

impl QuartPos {
    pub const BITS: usize = 2;
    pub const SIZE: usize = 1 << Self::BITS;

    pub const fn new(x: i32, y: i32, z: i32) -> Self {
        Self { x, y, z }
    }

    pub const fn of(pos: BlockPos) -> Self {
        let pos = pos.as_ivec3();
        Self::new(
            pos.x >> Self::BITS,
            pos.y >> Self::BITS,
            pos.z >> Self::BITS,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_negative_block_rounds_down_to_its_cell() {
        let quart = QuartPos::of(BlockPos::new(-1, 17, -16));
        assert_eq!(quart, QuartPos::new(-1, 4, -4));
    }
}
