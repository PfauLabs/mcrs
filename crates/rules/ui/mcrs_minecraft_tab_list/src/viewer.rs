use alloc::vec::Vec;
use core::cmp::Ordering;

use uuid::Uuid;

use crate::changes::{Changes, Packet, Step};
use crate::diff::{Moved, TabDiff};
use crate::entry::TabEntry;
use crate::row::Override;
use crate::table::{TabScratch, TabTable};

#[derive(Clone, Copy, Debug)]
pub struct Viewer<'a> {
    pub id: Uuid,
    pub sees: &'a [Uuid],
}

#[derive(Debug, Default)]
pub struct TabPatch {
    own: Changes,
    replaces_roster: bool,
    replaced_fields: u64,
    overrides: Vec<Override>,
}

impl TabPatch {
    #[must_use]
    pub fn own(&self) -> &Changes {
        &self.own
    }

    #[must_use]
    pub fn takes(&self, shared: &Packet<'_>) -> bool {
        match shared {
            Packet::Unlist(_) | Packet::Remove(_) | Packet::Add(_) => !self.replaces_roster,
            Packet::Update { fields, .. } => self.replaced_fields & fields.bit() == 0,
        }
    }

    fn clear(&mut self) {
        self.own.clear();
        self.replaces_roster = false;
        self.replaced_fields = 0;
    }

    fn replaces(&self, step: Step) -> bool {
        match step {
            Step::Keep => false,
            Step::Change(fields) => self.replaced_fields & fields.bit() != 0,
            Step::Roster => self.replaces_roster,
        }
    }

    fn replaces_any(&self) -> bool {
        self.replaces_roster || self.replaced_fields != 0
    }
}

#[derive(Debug, Default)]
pub struct TabViewer {
    overrides: Vec<Override>,
}

impl TabViewer {
    #[must_use]
    pub fn follows_table(&self) -> bool {
        self.overrides.is_empty()
    }

    #[must_use]
    pub fn follows_table_at(&self, uuid: &Uuid) -> bool {
        find(&self.overrides, uuid).is_none()
    }

    #[must_use]
    pub fn row<'a>(&'a self, table: &'a TabTable, uuid: &Uuid) -> Option<&'a TabEntry> {
        match find(&self.overrides, uuid) {
            Some(own) => own.entry.as_ref(),
            None => table.wanted().get(uuid),
        }
    }

    pub fn rows<'a>(&'a self, table: &'a TabTable) -> impl Iterator<Item = &'a TabEntry> + Clone {
        let common = table.wanted().entries().iter();
        let common = common.filter(|entry| find(&self.overrides, &entry.uuid).is_none());
        common.chain(self.overrides.iter().filter_map(|row| row.entry.as_ref()))
    }

    pub fn patch(
        &mut self,
        viewer: &Viewer<'_>,
        table: &TabTable,
        diff: &TabDiff,
        scratch: &mut TabScratch,
        patch: &mut TabPatch,
    ) {
        patch.clear();
        let mut overrides = core::mem::take(&mut patch.overrides);
        overrides.clear();
        table.overlay(viewer.id, viewer.sees, scratch, &mut overrides);
        overrides.sort_unstable_by_key(|row| row.uuid);
        self.push_own(&overrides, table, diff, patch);
        if patch.replaces_any() {
            for moved in &diff.moved {
                if patch.replaces(moved.step)
                    && find(&self.overrides, &moved.uuid).is_none()
                    && find(&overrides, &moved.uuid).is_none()
                {
                    patch
                        .own
                        .push(moved.step, moved.held.as_ref(), moved.wanted.as_ref());
                }
            }
        }
        patch.own.finish();
        self.overrides.clear();
        self.overrides.reserve_exact(overrides.len());
        self.overrides.extend_from_slice(&overrides);
        patch.overrides = overrides;
    }

    fn push_own(
        &self,
        wanted: &[Override],
        table: &TabTable,
        diff: &TabDiff,
        patch: &mut TabPatch,
    ) {
        patch.replaces_roster = !self.follows_roster(wanted, diff);
        let mut held = self.overrides.iter().peekable();
        let mut wanted = wanted.iter().peekable();
        loop {
            let first = match (held.peek(), wanted.peek()) {
                (None, None) => break,
                (Some(_), None) => Ordering::Less,
                (None, Some(_)) => Ordering::Greater,
                (Some(held), Some(wanted)) => held.uuid.cmp(&wanted.uuid),
            };
            let held = held.next_if(|_| first.is_le());
            let wanted = wanted.next_if(|_| first.is_ge());
            let Some(uuid) = held.or(wanted).map(|row| &row.uuid) else {
                break;
            };
            let moved = diff.find(uuid);
            let common = table.wanted().get(uuid);
            let common_held = moved.map_or(common, |moved| moved.held.as_ref());
            let shared = moved.filter(|moved| moved.step == Step::Roster && !patch.replaces_roster);
            let held = match shared {
                Some(moved) => moved.wanted.as_ref(),
                None => held.map_or(common_held, |row| row.entry.as_ref()),
            };
            let wanted = wanted.map_or(common, |row| row.entry.as_ref());
            let step = Step::between(&diff.measured, held, wanted);
            patch.own.push(step, held, wanted);
            if let Some(Moved {
                step: Step::Change(fields),
                ..
            }) = moved
            {
                patch.replaced_fields |= fields.bit();
            }
        }
    }

    fn follows_roster(&self, wanted: &[Override], diff: &TabDiff) -> bool {
        let roster = |own: &Override| {
            let moved = diff.find(&own.uuid);
            moved.filter(|moved| moved.step == Step::Roster)
        };
        let held_alike = self.overrides.iter().all(|own| {
            roster(own).is_none_or(|moved| match (&own.entry, &moved.held) {
                (None, None) => true,
                (Some(own), Some(common)) => own.same_profile(common),
                _ => false,
            })
        });
        let keeps_entry = |own: &Override| {
            let held = roster(own).and_then(|moved| moved.held.as_ref());
            held.zip(own.entry.as_ref())
                .is_some_and(|(held, wanted)| held.same_profile(wanted))
        };
        held_alike && !wanted.iter().any(keeps_entry)
    }
}

fn find<'a>(overrides: &'a [Override], uuid: &Uuid) -> Option<&'a Override> {
    let at = overrides.binary_search_by(|row| row.uuid.cmp(uuid)).ok()?;
    overrides.get(at)
}
