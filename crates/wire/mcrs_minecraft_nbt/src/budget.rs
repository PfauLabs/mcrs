#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Budget {
    pub bytes: u64,
    pub tags: u64,
}

impl Budget {
    #[inline]
    pub const fn unlimited() -> Self {
        Self {
            bytes: u64::MAX,
            tags: u64::MAX,
        }
    }
}

impl Default for Budget {
    #[inline]
    fn default() -> Self {
        Self {
            bytes: 33_554_432,
            tags: 262_144,
        }
    }
}
