use serde::{Deserialize, Serialize};

const FULLY_FROZEN_TICKS: i32 = 140;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
pub struct FrozenTicks(pub i32);

impl FrozenTicks {
    #[must_use]
    pub const fn is_fully_frozen(self) -> bool {
        self.0 >= FULLY_FROZEN_TICKS
    }
}
