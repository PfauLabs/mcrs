use std::collections::{BTreeMap, BTreeSet};

use mcrs_engine_tile_delta::ViewerId;
use mcrs_minecraft_entity_key::EntityId;
use mcrs_minecraft_numeric::{Itself, OnEqual, SortedVec};

#[derive(Debug, Default)]
pub(crate) struct HoldSet {
    by_viewer: BTreeMap<ViewerId, BTreeSet<EntityId>>,
    by_subject: BTreeMap<EntityId, SortedVec<ViewerId, Itself>>,
}

impl HoldSet {
    pub(crate) fn insert(&mut self, viewer: ViewerId, subject: EntityId) {
        if self.by_viewer.entry(viewer).or_default().insert(subject) {
            let holders = self.by_subject.entry(subject).or_default();
            holders.insert(viewer, OnEqual::Keep);
        }
    }

    pub(crate) fn remove(&mut self, viewer: ViewerId, subject: EntityId) -> bool {
        let Some(subjects) = self.by_viewer.get_mut(&viewer) else {
            return false;
        };
        let held = subjects.remove(&subject);
        if subjects.is_empty() {
            self.by_viewer.remove(&viewer);
        }
        if held {
            remove_holder(&mut self.by_subject, subject, viewer);
        }
        held
    }

    pub(crate) fn holders(&self, subject: EntityId) -> &[ViewerId] {
        self.by_subject.get(&subject).map_or(&[], |holders| holders)
    }

    pub(crate) fn contains(&self, viewer: ViewerId, subject: EntityId) -> bool {
        self.by_viewer
            .get(&viewer)
            .is_some_and(|subjects| subjects.contains(&subject))
    }

    pub(crate) fn held(&self) -> impl Iterator<Item = (EntityId, &[ViewerId])> {
        self.by_subject
            .iter()
            .map(|(&subject, holders)| (subject, &**holders))
    }

    pub(crate) fn remove_viewer(&mut self, viewer: ViewerId) {
        for subject in self.by_viewer.remove(&viewer).unwrap_or_default() {
            remove_holder(&mut self.by_subject, subject, viewer);
        }
    }
}

fn remove_holder(
    by_subject: &mut BTreeMap<EntityId, SortedVec<ViewerId, Itself>>,
    subject: EntityId,
    viewer: ViewerId,
) {
    let Some(holders) = by_subject.get_mut(&subject) else {
        return;
    };
    holders.remove(&viewer);
    if holders.is_empty() {
        by_subject.remove(&subject);
    }
}
