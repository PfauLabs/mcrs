use crate::layout::{ARMOUR_LIMIT, STACK_LIMIT};
use crate::{ArmourSlot, INVENTORY_SLOTS, SlotFilter};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Holder {
    Inventory,
    Cursor,
    CraftGrid,
    CraftResult,
}

impl Holder {
    #[must_use]
    pub const fn slot_count(self) -> u16 {
        match self {
            Self::Inventory => INVENTORY_SLOTS,
            Self::Cursor | Self::CraftResult => 1,
            Self::CraftGrid => 4,
        }
    }

    #[must_use]
    pub fn slot(self, index: u16) -> Option<SlotRule> {
        if index >= self.slot_count() {
            return None;
        }
        let filter = match self {
            Self::Inventory => {
                ArmourSlot::from_index(index).map_or(SlotFilter::Any, SlotFilter::Armour)
            }
            Self::Cursor | Self::CraftGrid => SlotFilter::Any,
            Self::CraftResult => SlotFilter::CraftResult,
        };
        let limit = match filter {
            SlotFilter::Armour(_) => ARMOUR_LIMIT,
            SlotFilter::Any | SlotFilter::CraftResult => STACK_LIMIT,
        };
        Some(SlotRule { limit, filter })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SlotRule {
    pub limit: u8,
    pub filter: SlotFilter,
}
