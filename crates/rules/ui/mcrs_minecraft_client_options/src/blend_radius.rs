use serde::{Deserialize, Serialize};

use crate::OptionsError;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "u8", into = "u8")]
pub struct BlendRadius(u8);

impl BlendRadius {
    pub const MAX: u8 = 7;
}

impl Default for BlendRadius {
    fn default() -> Self {
        Self(2)
    }
}

impl TryFrom<u8> for BlendRadius {
    type Error = OptionsError;

    fn try_from(radius: u8) -> Result<Self, OptionsError> {
        if radius <= Self::MAX {
            Ok(Self(radius))
        } else {
            Err(OptionsError::BiomeBlendRadius(radius))
        }
    }
}

impl From<BlendRadius> for u8 {
    fn from(radius: BlendRadius) -> Self {
        radius.0
    }
}
