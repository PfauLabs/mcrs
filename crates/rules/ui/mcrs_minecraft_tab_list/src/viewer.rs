use alloc::vec::Vec;
use core::cmp::Ordering;

use uuid::Uuid;

use crate::changes::{Changes, Packet, Step};
use crate::diff::TabDiff;
use crate::entry::TabEntry;
use crate::look::Look;
use crate::row::Override;
use crate::table::{TabScratch, TabTable};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeptPlayer {
    pub player: Uuid,
    pub look: Look,
}

#[derive(Clone, Copy, Debug)]
pub struct Viewer<'a> {
    pub id: Uuid,
    pub sees: &'a [Uuid],
    pub kept: &'a [KeptPlayer],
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
            Packet::Remove(_) | Packet::Add(_) => !self.replaces_roster,
            Packet::Update { fields, .. } => self.replaced_fields & fields.bit() == 0,
        }
    }

    fn clear(&mut self) {
        self.own.clear();
        self.replaces_roster = false;
        self.replaced_fields = 0;
    }

    fn replace(&mut self, step: Step) {
        match step {
            Step::Keep => {}
            Step::Change(fields) => self.replaced_fields |= fields.bit(),
            Step::Roster => self.replaces_roster = true,
        }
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
        keep_unlisted(&mut overrides, viewer.kept, table);
        self.push_own(&overrides, table, diff, patch);
        if patch.replaces_any() {
            for moved in &diff.moved {
                if patch.replaces(moved.step())
                    && find(&self.overrides, &moved.uuid).is_none()
                    && find(&overrides, &moved.uuid).is_none()
                {
                    patch.own.push(moved.held.as_ref(), moved.wanted.as_ref());
                }
            }
        }
        patch.own.finish();
        self.overrides.clone_from(&overrides);
        patch.overrides = overrides;
    }

    fn push_own(
        &self,
        wanted: &[Override],
        table: &TabTable,
        diff: &TabDiff,
        patch: &mut TabPatch,
    ) {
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
            patch.own.push(
                held.map_or(common_held, |row| row.entry.as_ref()),
                wanted.map_or(common, |row| row.entry.as_ref()),
            );
            if let Some(moved) = moved {
                patch.replace(moved.step());
            }
        }
    }
}

fn find<'a>(overrides: &'a [Override], uuid: &Uuid) -> Option<&'a Override> {
    let at = overrides.binary_search_by(|row| row.uuid.cmp(uuid)).ok()?;
    overrides.get(at)
}

fn keep_unlisted(overrides: &mut Vec<Override>, kept: &[KeptPlayer], table: &TabTable) {
    let rows = overrides.len();
    for kept in kept {
        let entry = Some(TabEntry::unlisted(kept.player, kept.look));
        let sorted = overrides.get_mut(..rows).unwrap_or_default();
        if let Ok(at) = sorted.binary_search_by(|row| row.uuid.cmp(&kept.player)) {
            if let Some(row) = sorted.get_mut(at)
                && row.entry.is_none()
            {
                row.entry = entry;
            }
        } else if table.wanted().get(&kept.player).is_none() {
            overrides.push(Override {
                uuid: kept.player,
                entry,
            });
        }
    }
    if overrides.len() > rows {
        overrides.sort_unstable_by_key(|row| row.uuid);
        overrides.dedup_by_key(|row| row.uuid);
    }
}
