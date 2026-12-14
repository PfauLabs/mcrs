use alloc::vec::Vec;

use crate::Decision;
use mcrs_minecraft_brain::Cadence;
use mcrs_minecraft_brain::PlayerRow;
use mcrs_minecraft_entity_key::EntityId;
use mcrs_minecraft_entity_key::EntityUuid;

#[derive(Clone, Debug, PartialEq)]
pub struct TileBrains<B> {
    pub(crate) keys: Vec<EntityUuid>,
    pub(crate) rows: Vec<BrainRow<B>>,
    pub(crate) near_players: Vec<PlayerRow>,
    pub(crate) decisions: Vec<Decision>,
    pub(crate) evaluations: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct BrainRow<B> {
    pub(crate) mob: EntityId,
    pub(crate) cadence: Cadence,
    pub(crate) wake: u64,
    pub(crate) brain: B,
}

impl<B> Default for TileBrains<B> {
    fn default() -> Self {
        Self {
            keys: Vec::new(),
            rows: Vec::new(),
            near_players: Vec::new(),
            decisions: Vec::new(),
            evaluations: 0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BrainEntry<'a, B> {
    pub mob: EntityId,
    pub key: EntityUuid,
    pub cadence: Cadence,
    pub wake: u64,
    pub brain: &'a B,
}

impl<B> TileBrains<B> {
    #[must_use]
    pub fn len(&self) -> usize {
        self.rows.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    #[must_use]
    pub const fn evaluations(&self) -> u64 {
        self.evaluations
    }

    pub fn iter(&self) -> impl Iterator<Item = BrainEntry<'_, B>> {
        self.keys
            .iter()
            .zip(&self.rows)
            .map(|(&key, row)| BrainEntry {
                mob: row.mob,
                key,
                cadence: row.cadence,
                wake: row.wake,
                brain: &row.brain,
            })
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "partition_point returns an index of at most the length, and keys and rows have the same length"
    )]
    pub(crate) fn insert(
        &mut self,
        mob: EntityId,
        key: EntityUuid,
        cadence: Cadence,
        wake: u64,
        brain: B,
    ) {
        let at = self.keys.partition_point(|other| *other < key);
        self.keys.insert(at, key);
        self.rows.insert(
            at,
            BrainRow {
                mob,
                cadence,
                wake,
                brain,
            },
        );
    }

    pub(crate) fn remove(&mut self, key: &EntityUuid) -> Option<Removed<B>> {
        let at = self.keys.binary_search(key).ok()?;
        let row = self.rows.extract_if(at..=at, |_| true).next()?;
        let key = self.keys.extract_if(at..=at, |_| true).next()?;
        Some(Removed {
            mob: row.mob,
            key,
            cadence: row.cadence,
            wake: row.wake,
            brain: row.brain,
        })
    }

    pub(crate) fn remove_all(&mut self, keys: &[EntityUuid]) -> Vec<Removed<B>> {
        let leaves: Vec<bool> = self
            .keys
            .iter()
            .map(|key| keys.binary_search(key).is_ok())
            .collect();
        let rows = extract(&mut self.rows, &leaves);
        let removed_keys = extract(&mut self.keys, &leaves);
        removed_keys
            .into_iter()
            .zip(rows)
            .map(|(key, row)| Removed {
                mob: row.mob,
                key,
                cadence: row.cadence,
                wake: row.wake,
                brain: row.brain,
            })
            .collect()
    }

    pub(crate) fn insert_all(&mut self, entries: Vec<Removed<B>>) {
        if entries.is_empty() {
            return;
        }
        let count = self.rows.len().saturating_add(entries.len());
        let mut merged = TileBrains {
            keys: Vec::with_capacity(count),
            rows: Vec::with_capacity(count),
            near_players: core::mem::take(&mut self.near_players),
            decisions: core::mem::take(&mut self.decisions),
            evaluations: self.evaluations,
        };
        let mut held = core::mem::take(self).into_entries().peekable();
        let mut entries = entries.into_iter().peekable();
        loop {
            let next = match (held.peek(), entries.peek()) {
                (Some(old), Some(new)) if new.key < old.key => entries.next(),
                (Some(_), _) => held.next(),
                (None, _) => entries.next(),
            };
            let Some(entry) = next else {
                break;
            };
            merged.keys.push(entry.key);
            merged.rows.push(BrainRow {
                mob: entry.mob,
                cadence: entry.cadence,
                wake: entry.wake,
                brain: entry.brain,
            });
        }
        *self = merged;
    }

    fn into_entries(self) -> impl Iterator<Item = Removed<B>> {
        self.keys
            .into_iter()
            .zip(self.rows)
            .map(|(key, row)| Removed {
                mob: row.mob,
                key,
                cadence: row.cadence,
                wake: row.wake,
                brain: row.brain,
            })
    }

    pub(crate) fn position(&self, mob: EntityId) -> Option<usize> {
        self.rows.iter().position(|row| row.mob == mob)
    }
}

pub(crate) struct Removed<B> {
    pub(crate) mob: EntityId,
    pub(crate) key: EntityUuid,
    pub(crate) cadence: Cadence,
    pub(crate) wake: u64,
    pub(crate) brain: B,
}

fn extract<T>(column: &mut Vec<T>, leaves: &[bool]) -> Vec<T> {
    let mut flags = leaves.iter();
    column
        .extract_if(.., |_| flags.next().copied().unwrap_or(false))
        .collect()
}
