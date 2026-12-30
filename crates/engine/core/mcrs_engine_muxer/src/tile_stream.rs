use std::collections::BTreeSet;

use mcrs_engine_tile_delta::ViewerId;
use mcrs_minecraft_entity_key::EntityId;
use mcrs_minecraft_numeric::{OnEqual, SortKey, SortedVec};

#[derive(Debug, Default)]
pub(crate) struct TileStream {
    pub(crate) ranged: SortedVec<RangedSubject, BySubject>,
    pub(crate) watchers: BTreeSet<ViewerId>,
}

impl TileStream {
    pub(crate) fn is_empty(&self) -> bool {
        self.ranged.is_empty() && self.watchers.is_empty()
    }

    pub(crate) fn insert_ranged(&mut self, subject: EntityId, range: u32) {
        self.ranged
            .insert(RangedSubject { subject, range }, OnEqual::Replace);
    }

    pub(crate) fn remove_ranged(&mut self, subject: EntityId) {
        self.ranged.remove(&subject);
    }

    pub(crate) fn range_of(&self, subject: EntityId) -> Option<u32> {
        let at = self.ranged_at(subject).ok()?;
        self.ranged.get(at).map(|entry| entry.range)
    }

    fn ranged_at(&self, subject: EntityId) -> Result<usize, usize> {
        self.ranged
            .binary_search_by_key(&subject, |entry| entry.subject)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RangedSubject {
    pub(crate) subject: EntityId,
    pub(crate) range: u32,
}

pub(crate) struct BySubject;

impl SortKey<'_, RangedSubject> for BySubject {
    type Key = EntityId;

    fn key(entry: &RangedSubject) -> EntityId {
        entry.subject
    }
}
