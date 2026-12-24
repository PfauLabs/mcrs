use alloc::vec::Vec;

use uuid::Uuid;

use crate::entry::{Fields, TabEntry};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Change {
    pub fields: Fields,
    pub entry: TabEntry,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Packet<'a> {
    Remove(&'a [Uuid]),
    Update {
        fields: Fields,
        changes: &'a [Change],
    },
    Add(&'a [TabEntry]),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Changes {
    removed: Vec<Uuid>,
    changed: Vec<Change>,
    added: Vec<TabEntry>,
}

impl Changes {
    pub fn packets(&self) -> impl Iterator<Item = Packet<'_>> {
        let removed = (!self.removed.is_empty()).then_some(Packet::Remove(&self.removed));
        let same_fields = |a: &Change, b: &Change| a.fields == b.fields;
        let changed = self.changed.chunk_by(same_fields).filter_map(|changes| {
            let fields = changes.first()?.fields;
            Some(Packet::Update { fields, changes })
        });
        let added = (!self.added.is_empty()).then_some(Packet::Add(&self.added));
        removed.into_iter().chain(changed).chain(added)
    }

    pub(crate) fn clear(&mut self) {
        self.removed.clear();
        self.changed.clear();
        self.added.clear();
    }

    pub(crate) fn push(&mut self, held: Option<&TabEntry>, wanted: Option<&TabEntry>) {
        match (Step::between(held, wanted), held, wanted) {
            (Step::Change(fields), _, Some(&entry)) => self.changed.push(Change { fields, entry }),
            (Step::Roster, held, wanted) => {
                self.removed.extend(held.map(|entry| entry.uuid));
                self.added.extend(wanted);
            }
            _ => {}
        }
    }

    pub(crate) fn finish(&mut self) {
        self.changed
            .sort_unstable_by_key(|change| (change.fields, change.entry.uuid));
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Step {
    Keep,
    Change(Fields),
    Roster,
}

impl Step {
    pub(crate) fn between(held: Option<&TabEntry>, wanted: Option<&TabEntry>) -> Self {
        match (held, wanted) {
            (None, None) => Self::Keep,
            (Some(held), Some(wanted)) if held.same_profile(wanted) => {
                let fields = Fields::between(held, wanted);
                if fields.is_empty() {
                    Self::Keep
                } else {
                    Self::Change(fields)
                }
            }
            _ => Self::Roster,
        }
    }
}
