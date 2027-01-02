bitflags::bitflags! {
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct ControlFlags: u8 {
        const MOVE = 1;
        const LOOK = 2;
        const TARGET = 4;
        const JUMP = 8;
    }
}

impl ControlFlags {
    pub const COUNT: usize = 4;

    pub fn slots(self) -> impl Iterator<Item = usize> {
        (0..Self::COUNT).filter(move |slot| self.bits() & (1 << slot) != 0)
    }
}
