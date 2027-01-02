use core::num::NonZeroU32;

use crate::remains::Remains;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AfterMove {
    Land,
    Fall,
    Expire(Remains),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Ground {
    Airborne,
    OnGround,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct Settings {
    pub max_age: Option<NonZeroU32>,
}

impl Settings {
    #[must_use]
    pub fn new(max_age: Option<NonZeroU32>) -> Self {
        Self { max_age }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self::new(NonZeroU32::new(600))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct WorldHeight {
    pub min_y: i32,
    pub height: u32,
}

impl WorldHeight {
    #[must_use]
    pub(crate) fn is_outside(self, y: i32) -> bool {
        let top = i64::from(self.min_y) + i64::from(self.height) - 1;
        y <= self.min_y || i64::from(y) > top
    }
}
