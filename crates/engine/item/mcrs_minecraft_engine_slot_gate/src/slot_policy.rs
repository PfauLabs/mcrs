use alloc::vec::Vec;

use bevy_ecs::component::Component;
use mcrs_minecraft_engine_item::SLOT_LIMIT;
use mcrs_minecraft_numeric::{OnEqual, SortKey, SortedVec};

use crate::Gate;
use crate::SlotAccess;

#[derive(Component, Clone, Debug, PartialEq)]
pub struct SlotPolicy {
    rest: SlotAccess,
    exceptions: SortedVec<(u16, SlotAccess), ByIndex>,
    settable: u32,
}

struct ByIndex;

impl SortKey<'_, (u16, SlotAccess)> for ByIndex {
    type Key = u16;

    fn key(&(index, _): &(u16, SlotAccess)) -> u16 {
        index
    }
}

impl SlotPolicy {
    #[must_use]
    pub fn uniform(access: SlotAccess) -> Self {
        Self {
            rest: access,
            exceptions: SortedVec::new(),
            settable: u32::MAX,
        }
    }

    #[must_use]
    pub fn locked() -> Self {
        Self::uniform(SlotAccess {
            limit: SLOT_LIMIT,
            take: Gate::Refuses,
            place: Gate::Refuses,
        })
    }

    #[must_use]
    pub fn access(&self, index: u16) -> SlotAccess {
        let entry = self.find(index).ok().and_then(|at| self.exceptions.get(at));
        entry.map_or(self.rest, |&(_, access)| access).clamped()
    }

    pub fn set(&mut self, index: u16, access: SlotAccess) {
        if u32::from(index) >= self.settable {
            return;
        }
        if access == self.rest {
            self.exceptions.remove(&index);
            return;
        }
        if self.find(index).is_err() {
            self.exceptions.reserve_exact(1);
        }
        self.exceptions.insert((index, access), OnEqual::Replace);
    }

    fn find(&self, index: u16) -> Result<usize, usize> {
        self.exceptions.binary_search_by_key(&index, |&(at, _)| at)
    }
}

impl FromIterator<SlotAccess> for SlotPolicy {
    fn from_iter<I: IntoIterator<Item = SlotAccess>>(entries: I) -> Self {
        let mut len = 0_u32;
        let mut exceptions: Vec<(u16, SlotAccess)> = (0..=u16::MAX)
            .zip(entries)
            .inspect(|_| len = len.saturating_add(1))
            .filter(|&(_, access)| access != SlotAccess::OPEN)
            .collect();
        exceptions.shrink_to_fit();
        Self {
            rest: SlotAccess::OPEN,
            exceptions: exceptions.into(),
            settable: len,
        }
    }
}
