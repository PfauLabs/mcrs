use core::hash::Hash;
use core::hash::Hasher;

use mcrs_minecraft_random::fnv1a;

#[derive(Clone, Copy, Debug)]
pub struct GoalKey {
    hash: u64,
    name: &'static str,
}

impl GoalKey {
    #[must_use]
    pub const fn new(name: &'static str) -> Self {
        Self {
            hash: fnv1a(name.as_bytes()),
            name,
        }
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
