use alloc::vec::Vec;
use core::cmp::Ordering;

use uuid::Uuid;

use crate::changes::{Changes, Step};
use crate::entry::{Field, Fields, TabEntry};
use crate::table::TabRows;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Moved {
    pub(crate) uuid: Uuid,
    pub(crate) held: Option<TabEntry>,
    pub(crate) wanted: Option<TabEntry>,
    pub(crate) step: Step,
}

#[derive(Debug, Default)]
pub struct TabDiff {
    pub(crate) moved: Vec<Moved>,
    pub(crate) measured: Vec<Uuid>,
    changes: Changes,
}

impl TabDiff {
    #[must_use]
    pub fn changes(&self) -> &Changes {
        &self.changes
    }

    pub fn compute(&mut self, held: &TabRows, wanted: &TabRows) {
        self.clear();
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
            let step = Step::between(&[], held.as_ref(), wanted.as_ref());
            if step != Step::Keep
                && let Some(uuid) = held.or(wanted).map(|entry| entry.uuid)
            {
                self.changes.push(step, held.as_ref(), wanted.as_ref());
                self.moved.push(Moved {
                    uuid,
                    held,
                    wanted,
                    step,
                });
            }
        }
        self.changes.finish();
    }

    pub fn measure(&mut self, rows: &TabRows, players: &[Uuid]) {
        self.clear();
        self.measured.extend_from_slice(players);
        self.measured.sort_unstable();
        self.measured.dedup();
        let step = Step::Change(Fields::from_iter([Field::Latency]));
        for player in &self.measured {
            for entry in rows.measured_of(player) {
                self.changes.push(step, Some(entry), Some(entry));
                self.moved.push(Moved {
                    uuid: entry.uuid,
                    held: Some(*entry),
                    wanted: Some(*entry),
                    step,
                });
            }
        }
        self.moved.sort_unstable_by_key(|moved| moved.uuid);
        self.changes.finish();
    }

    fn clear(&mut self) {
        self.moved.clear();
        self.measured.clear();
        self.changes.clear();
    }

    pub(crate) fn find(&self, uuid: &Uuid) -> Option<&Moved> {
        let at = self
            .moved
            .binary_search_by(|moved| moved.uuid.cmp(uuid))
            .ok()?;
        self.moved.get(at)
    }
}
