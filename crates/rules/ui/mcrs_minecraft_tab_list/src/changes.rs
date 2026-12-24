use alloc::vec::Vec;

use uuid::Uuid;

use crate::entry::{EntryName, Field, Fields, TabEntry};
use crate::look::RowLatency;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Change {
    pub fields: Fields,
    pub entry: TabEntry,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Packet<'a> {
    Unlist(&'a [Uuid]),
    Remove(&'a [Uuid]),
    Update {
        fields: Fields,
        changes: &'a [Change],
    },
    Add(&'a [TabEntry]),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Changes {
    unlisted: Vec<Uuid>,
    removed: Vec<Uuid>,
    changed: Vec<Change>,
    added: Vec<TabEntry>,
}

impl Changes {
    pub fn packets(&self) -> impl Iterator<Item = Packet<'_>> + Clone {
        let unlisted = (!self.unlisted.is_empty()).then_some(Packet::Unlist(&self.unlisted));
        let removed = (!self.removed.is_empty()).then_some(Packet::Remove(&self.removed));
        let same_fields = |a: &Change, b: &Change| a.fields == b.fields;
        let changed = self.changed.chunk_by(same_fields).filter_map(|changes| {
            let fields = changes.first()?.fields;
            Some(Packet::Update { fields, changes })
        });
        let added = (!self.added.is_empty()).then_some(Packet::Add(&self.added));
        unlisted
            .into_iter()
            .chain(removed)
            .chain(changed)
            .chain(added)
    }

    pub(crate) fn clear(&mut self) {
        self.unlisted.clear();
        self.removed.clear();
        self.changed.clear();
        self.added.clear();
    }

    pub(crate) fn push(&mut self, step: Step, held: Option<&TabEntry>, wanted: Option<&TabEntry>) {
        match (step, held, wanted) {
            (Step::Change(fields), _, Some(&entry)) => self.changed.push(Change { fields, entry }),
            (Step::Roster, Some(held), None) if held.profile_name == EntryName::Player => {
                self.unlisted.push(held.uuid);
            }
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

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Occasion {
    #[default]
    Change,
    Measurement,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Step {
    Keep,
    Change(Fields),
    Roster,
}

impl Step {
    pub(crate) fn between(
        occasion: Occasion,
        held: Option<&TabEntry>,
        wanted: Option<&TabEntry>,
    ) -> Self {
        match (held, wanted) {
            (None, None) => Self::Keep,
            (Some(held), Some(wanted)) if held.same_profile(wanted) => {
                let mut fields = Fields::between(held, wanted);
                if occasion == Occasion::Measurement
                    && matches!(wanted.look.latency, RowLatency::MeasuredOf(_))
                {
                    fields = fields.with(Field::Latency);
                }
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
