use core::num::NonZeroU32;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct NoiseSettings {
    #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
    pub min_y: i32,
    #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
    pub height: NonZeroU32,
}

impl NoiseSettings {
    pub const fn new(min_y: i32, height: NonZeroU32) -> Self {
        NoiseSettings { min_y, height }
    }
}
