use alloc::vec::Vec;

use mcrs_minecraft_entity_key::EntityId;
use mcrs_minecraft_numeric::{SortKey, SortedVec};

use crate::band::{Band, Pace};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shown {
    pub subject: EntityId,
    pub band: Band,
}

#[derive(Debug)]
struct BySubject;

impl SortKey<'_, Shown> for BySubject {
    type Key = EntityId;

    fn key(shown: &Shown) -> EntityId {
        shown.subject
    }
}

#[derive(Debug, Default)]
pub struct ShownSet {
    subjects: SortedVec<Shown, BySubject>,
    pace: Pace,
}

impl ShownSet {
    #[must_use]
    pub fn as_slice(&self) -> &[Shown] {
        &self.subjects
    }

    pub fn remove(&mut self, subject: EntityId) -> bool {
        self.subjects.remove(&subject).is_some()
    }

    pub(crate) fn set_pace(&mut self, in_reach: usize, full_rate: usize) -> Pace {
        self.pace = self.pace.after(in_reach, full_rate);
        self.pace
    }

    pub(crate) fn slot(&self, subject: EntityId) -> Option<usize> {
        self.subjects
            .binary_search_by_key(&subject, |shown| shown.subject)
            .ok()
    }

    pub(crate) fn settle(&mut self, ranks: &[Option<usize>], dropped: &mut Vec<EntityId>) {
        let pace = self.pace;
        let mut ranks = ranks.iter();
        let lost = self.subjects.extract_if(|shown| {
            let Some(&Some(rank)) = ranks.next() else {
                return true;
            };
            shown.band = pace.band(rank, Some(shown.band));
            false
        });
        dropped.extend(lost.map(|shown| shown.subject));
    }

    pub(crate) fn admit(&mut self, gained: &[Shown]) {
        self.subjects.extend(gained.iter().copied());
    }
}
