use serde::de::{Error, Unexpected};
use serde::{Deserialize, Deserializer, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
pub struct MaxViewDistance(u8);

impl MaxViewDistance {
    pub const MIN: Self = Self(2);
    pub const DEFAULT: Self = Self(16);
    pub const MAX: Self = Self(96);

    #[must_use]
    pub const fn new(columns: u8) -> Option<Self> {
        if columns < Self::MIN.0 || columns > Self::MAX.0 {
            return None;
        }
        Some(Self(columns))
    }

    #[must_use]
    pub const fn columns(self) -> u8 {
        self.0
    }

    #[must_use]
    pub fn in_force(player: Option<Self>, dimension: Option<Self>) -> Self {
        player.or(dimension).unwrap_or_default()
    }
}

impl Default for MaxViewDistance {
    fn default() -> Self {
        Self::DEFAULT
    }
}

impl<'de> Deserialize<'de> for MaxViewDistance {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let columns = u8::deserialize(deserializer)?;
        Self::new(columns).ok_or_else(|| {
            D::Error::invalid_value(
                Unexpected::Unsigned(columns.into()),
                &"a view distance limit",
            )
        })
    }
}
