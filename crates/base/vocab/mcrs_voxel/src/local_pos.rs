use crate::BlockPos;

#[derive(Copy, Clone, PartialEq, Eq, Hash, Debug)]
pub struct LocalPos(u16);

impl LocalPos {
    pub const COUNT: usize = 4096;

    pub const fn new(x: u8, y: u8, z: u8) -> Self {
        Self((x as u16 & 15) | ((z as u16 & 15) << 4) | ((y as u16 & 15) << 8))
    }

    pub const fn from_index(index: usize) -> Self {
        Self((index & 0xFFF) as u16)
    }

    pub const fn index(self) -> usize {
        self.0 as usize
    }

    pub const fn x(self) -> u8 {
        (self.0 & 15) as u8
    }

    pub const fn z(self) -> u8 {
        ((self.0 >> 4) & 15) as u8
    }

    pub const fn y(self) -> u8 {
        ((self.0 >> 8) & 15) as u8
    }

    pub fn all() -> impl Iterator<Item = LocalPos> {
        (0..Self::COUNT).map(LocalPos::from_index)
    }

    pub const fn packed_xz(self) -> u8 {
        (self.x() << 4) | self.z()
    }
}

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub struct SectionUpdate {
    pub state: u32,
    pub local: LocalPos,
}

impl SectionUpdate {
    pub const LOCAL_BITS: u32 = 12;

    pub const fn pack(self) -> i64 {
        ((self.state as i64) << Self::LOCAL_BITS)
            | ((self.local.x() as i64) << 8)
            | ((self.local.z() as i64) << 4)
            | self.local.y() as i64
    }

    pub fn unpack(entry: i64) -> Option<Self> {
        let state = u32::try_from(entry >> Self::LOCAL_BITS).ok()?;
        let part = |shift: u32| ((entry >> shift) & 15) as u8;
        Some(Self {
            state,
            local: LocalPos::new(part(8), part(0), part(4)),
        })
    }
}

impl From<BlockPos> for LocalPos {
    fn from(pos: BlockPos) -> Self {
        Self::new(pos.x as u8, pos.y as u8, pos.z as u8)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_pos_packs_x_then_z_then_y() {
        let pos = LocalPos::new(3, 7, 11);
        assert_eq!(pos.index(), 3 | (11 << 4) | (7 << 8));
        assert_eq!((pos.x(), pos.y(), pos.z()), (3, 7, 11));
        assert_eq!(LocalPos::from(BlockPos::new(-13, 23, -5)), pos);
    }

    #[test]
    fn section_update_packs_state_above_x_z_y() {
        let update = SectionUpdate {
            state: 77,
            local: LocalPos::new(3, 7, 11),
        };
        assert_eq!(update.pack(), (77 << 12) | (3 << 8) | (11 << 4) | 7);
        assert_eq!(SectionUpdate::unpack(update.pack()), Some(update));
        assert_eq!(SectionUpdate::unpack(-1), None);
    }
}
