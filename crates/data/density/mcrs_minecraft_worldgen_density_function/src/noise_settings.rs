use core::num::NonZeroU32;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NoiseSettings {
    pub min_y: i32,
    pub height: NonZeroU32,
}

impl NoiseSettings {
    pub const fn new(min_y: i32, height: NonZeroU32) -> Self {
        NoiseSettings { min_y, height }
    }
}
