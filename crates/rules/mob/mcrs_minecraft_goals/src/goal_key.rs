use core::hash::Hash;
use core::hash::Hasher;

const FNV_OFFSET: u64 = 0xCBF2_9CE4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01B3;

#[derive(Clone, Copy, Debug)]
pub struct GoalKey {
    hash: u64,
    name: &'static str,
}

impl GoalKey {
    #[must_use]
    pub const fn new(name: &'static str) -> Self {
        let mut hash = FNV_OFFSET;
        let mut left = name.as_bytes();
        while let [byte, rest @ ..] = left {
            hash = (hash ^ *byte as u64).wrapping_mul(FNV_PRIME);
            left = rest;
        }
        Self { hash, name }
    }

    #[must_use]
    pub const fn name(self) -> &'static str {
        self.name
    }
}

impl PartialEq for GoalKey {
    fn eq(&self, other: &Self) -> bool {
        self.hash == other.hash
    }
}

impl Eq for GoalKey {}

impl Hash for GoalKey {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.hash.hash(state);
    }
}
