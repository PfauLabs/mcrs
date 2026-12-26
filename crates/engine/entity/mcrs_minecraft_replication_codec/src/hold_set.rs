use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet};

use mcrs_engine_tile_delta::ViewerId;
use mcrs_minecraft_entity_key::EntityId;
use mcrs_minecraft_numeric::{Itself, OnEqual, SortedVec};

#[derive(Debug, Default, PartialEq)]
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

    pub(crate) fn remove_viewers(&mut self, viewers: &SortedVec<ViewerId, Itself>) {
        if let [viewer] = **viewers {
            self.remove_viewer(viewer);
            return;
        }
        let held: BTreeSet<EntityId> = viewers
            .iter()
            .filter_map(|viewer| self.by_viewer.remove(viewer))
            .flatten()
            .collect();
        for subject in held {
            if let Entry::Occupied(mut holders) = self.by_subject.entry(subject) {
                holders
                    .get_mut()
                    .retain(|holder| viewers.binary_search(holder).is_err());
                if holders.get().is_empty() {
                    holders.remove();
                }
            }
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

#[cfg(test)]
mod tests {
    use super::*;

    fn held_by(viewers: impl Iterator<Item = u32>) -> HoldSet {
        let mut holds = HoldSet::default();
        for viewer in viewers {
            for subject in [1, 2 + viewer % 3] {
                holds.insert(ViewerId(viewer), EntityId(subject));
            }
        }
        holds
    }

    #[test]
    fn viewers_that_leave_together_leave_the_holds_of_the_others() {
        let gone: [&[u32]; 5] = [
            &[],
            &[5],
            &[9, 0, 4, 77],
            &[0, 3, 6, 9],
            &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9],
        ];
        for gone in gone {
            let mut together = held_by(0..10);
            together.remove_viewers(&gone.iter().copied().map(ViewerId).collect());

            assert_eq!(
                together,
                held_by((0..10).filter(|viewer| !gone.contains(viewer))),
                "{gone:?}"
            );
        }
    }
}
