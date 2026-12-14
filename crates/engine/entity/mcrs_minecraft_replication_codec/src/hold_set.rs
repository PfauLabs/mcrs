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

    pub(crate) fn remove(&mut self, viewer: ViewerId, subject: EntityId) {
        if let Some(subjects) = self.by_viewer.get_mut(&viewer) {
            subjects.remove(&subject);
            if subjects.is_empty() {
                self.by_viewer.remove(&viewer);
            }
        }
        remove_holder(&mut self.by_subject, subject, viewer);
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

    pub(crate) fn remove_subject(&mut self, subject: EntityId) -> Vec<ViewerId> {
        let holders = self.by_subject.remove(&subject).unwrap_or_default();
        for viewer in &holders {
            if let Some(subjects) = self.by_viewer.get_mut(viewer) {
                subjects.remove(&subject);
                if subjects.is_empty() {
                    self.by_viewer.remove(viewer);
                }
            }
        }
        holders.into_iter().collect()
    }

    pub(crate) fn release_where(
        &mut self,
        viewer: ViewerId,
        mut release: impl FnMut(EntityId) -> bool,
    ) {
        let Some(subjects) = self.by_viewer.get_mut(&viewer) else {
            return;
        };
        let by_subject = &mut self.by_subject;
        subjects.retain(|&subject| {
            if !release(subject) {
                return true;
            }
            remove_holder(by_subject, subject, viewer);
            false
        });
        if subjects.is_empty() {
            self.by_viewer.remove(&viewer);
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
