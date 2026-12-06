use core::num::NonZeroU32;

use crate::fall::Fall;
use crate::remains::EntityDrops;
use crate::remains::Remains;
use crate::water_contact::WaterContact;

const OUTSIDE_AGE: u32 = 100;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AfterMove {
    Land,
    Fall,
    Expire(Remains),
}

impl Fall {
    #[must_use]
    #[cfg_attr(
        mcrs_lint,
        expect(
            mcrs::too_many_arguments,
            reason = "the landing check reads the ground and the water contact, the time limits read the age and the heights, and each value comes from another component"
        )
    )]
    pub fn after_move(
        &self,
        age: u32,
        settings: Settings,
        ground: Ground,
        water: WaterContact,
        cell_y: i32,
        height: WorldHeight,
        entity_drops: EntityDrops,
    ) -> AfterMove {
        if ground == Ground::OnGround || water == WaterContact::Wet {
            return AfterMove::Land;
        }
        let too_old = settings.max_age.is_some_and(|max_age| age > max_age.get());
        if too_old || (height.is_outside(cell_y) && age > OUTSIDE_AGE) {
            AfterMove::Expire(Remains::of(self.item_drop, entity_drops))
        } else {
            AfterMove::Fall
        }
    }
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
    pub fn is_outside(self, y: i32) -> bool {
        let top = i64::from(self.min_y) + i64::from(self.height) - 1;
        y <= self.min_y || i64::from(y) > top
    }
}
