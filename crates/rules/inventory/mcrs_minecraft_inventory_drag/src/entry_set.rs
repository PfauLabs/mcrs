#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EntrySet(u128);

impl EntrySet {
    #[must_use]
    pub const fn new() -> Self {
        Self(0)
    }

    #[must_use]
    pub fn len(self) -> u32 {
        self.0.count_ones()
    }

    #[must_use]
    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    #[must_use]
    pub fn contains(self, index: u16) -> bool {
        self.0 & entry_bit(index) != 0
    }

    pub fn insert(&mut self, index: u16) {
        self.0 |= entry_bit(index);
    }

    pub fn remove(&mut self, index: u16) {
        self.0 &= !entry_bit(index);
    }

    pub fn iter(self) -> impl Iterator<Item = u16> {
        (0..u128::BITS as u16).filter(move |index| self.contains(*index))
    }
}

fn entry_bit(index: u16) -> u128 {
    1u128.checked_shl(u32::from(index)).unwrap_or(0)
}
