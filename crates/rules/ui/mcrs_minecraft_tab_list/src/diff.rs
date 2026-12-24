use alloc::vec::Vec;
use core::cmp::Ordering;

use uuid::Uuid;

use crate::changes::{Changes, Step};
use crate::entry::TabEntry;
use crate::table::TabRows;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Moved {
    pub(crate) uuid: Uuid,
    pub(crate) held: Option<TabEntry>,
    pub(crate) wanted: Option<TabEntry>,
}

impl Moved {
    pub(crate) fn step(&self) -> Step {
        Step::between(self.held.as_ref(), self.wanted.as_ref())
    }
}

#[derive(Debug, Default)]
pub struct TabDiff {
    pub(crate) moved: Vec<Moved>,
    changes: Changes,
}

impl TabDiff {
    #[must_use]
    pub fn changes(&self) -> &Changes {
        &self.changes
    }

    pub fn compute(&mut self, held: &TabRows, wanted: &TabRows) {
        self.moved.clear();
        self.changes.clear();
        let mut held = held.entries().iter().copied().peekable();
        let mut wanted = wanted.entries().iter().copied().peekable();
        loop {
            let first = match (held.peek(), wanted.peek()) {
                (None, None) => break,
                (Some(_), None) => Ordering::Less,
                (None, Some(_)) => Ordering::Greater,
                (Some(held), Some(wanted)) => held.uuid.cmp(&wanted.uuid),
            };
            let held = held.next_if(|_| first.is_le());
            let wanted = wanted.next_if(|_| first.is_ge());
            if held != wanted
                && let Some(uuid) = held.or(wanted).map(|entry| entry.uuid)
            {
                self.changes.push(held.as_ref(), wanted.as_ref());
                self.moved.push(Moved { uuid, held, wanted });
            }
        }
        self.changes.finish();
    }

    pub(crate) fn find(&self, uuid: &Uuid) -> Option<&Moved> {
        let at = self
            .moved
            .binary_search_by(|moved| moved.uuid.cmp(uuid))
            .ok()?;
        self.moved.get(at)
    }
}
