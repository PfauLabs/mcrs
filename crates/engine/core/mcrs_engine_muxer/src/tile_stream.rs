use std::collections::BTreeSet;
use std::ops::RangeInclusive;

use crate::subscription::layer_ranks;
use mcrs_engine_tile_delta::{Tier, ViewerId};
use mcrs_minecraft_entity_key::EntityId;
use mcrs_minecraft_numeric::{Itself, OnEqual, SortKey, SortedVec};

#[derive(Debug, Default)]
pub(crate) struct TileStream {
    pub(crate) subjects: SortedVec<EntityId, Itself>,
    pub(crate) viewers: BTreeSet<ViewerId>,
    pub(crate) ranged: SortedVec<RangedSubject, BySubject>,
    pub(crate) watchers: BTreeSet<ViewerId>,
    pub(crate) unsent: [bool; Tier::ALL.len()],
}

impl TileStream {
    pub(crate) fn is_empty(&self) -> bool {
        self.subjects.is_empty()
            && self.viewers.is_empty()
            && self.ranged.is_empty()
            && self.watchers.is_empty()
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

    pub(crate) fn insert(&mut self, subject: EntityId) {
        self.subjects.insert(subject, OnEqual::Keep);
    }

    pub(crate) fn remove(&mut self, subject: EntityId) {
        self.subjects.remove(&subject);
    }

    pub(crate) fn rank(&self, subject: EntityId) -> Option<usize> {
        self.subjects.binary_search(&subject).ok()
    }

    pub(crate) fn layer(&self, layer: usize) -> &[EntityId] {
        let ranks = layer_ranks(layer);
        let rest = self.subjects.get(ranks.start..).unwrap_or_default();
        rest.get(..ranks.len()).unwrap_or(rest)
    }

    pub(crate) fn window(&self, layer: usize) -> Option<RangeInclusive<EntityId>> {
        let members = self.layer(layer);
        Some(*members.first()?..=*members.last()?)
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
