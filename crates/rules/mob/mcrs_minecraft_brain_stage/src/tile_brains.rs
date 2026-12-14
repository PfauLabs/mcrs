use alloc::vec::Vec;

use crate::Decision;
use mcrs_minecraft_brain::Cadence;
use mcrs_minecraft_brain::PlayerRow;
use mcrs_minecraft_entity_key::EntityId;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_numeric::{insert_sorted_by_key, remove_by_key};

#[derive(Clone, Debug, PartialEq)]
pub struct TileBrains<B> {
    pub(crate) rows: Vec<BrainRow<B>>,
    pub(crate) near_players: Vec<PlayerRow>,
    pub(crate) decisions: Vec<Decision>,
    pub(crate) evaluations: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct BrainRow<B> {
    pub(crate) mob: EntityId,
    pub(crate) key: EntityUuid,
    pub(crate) cadence: Cadence,
    pub(crate) wake: u64,
    pub(crate) brain: B,
}

impl<B> Default for TileBrains<B> {
    fn default() -> Self {
        Self {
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
        self.rows.iter().map(|row| BrainEntry {
            mob: row.mob,
            key: row.key,
            cadence: row.cadence,
            wake: row.wake,
            brain: &row.brain,
        })
    }

    pub(crate) fn insert(&mut self, row: BrainRow<B>) {
        insert_sorted_by_key(&mut self.rows, row, |row| row.key);
    }

    pub(crate) fn remove(&mut self, key: &EntityUuid) -> Option<BrainRow<B>> {
        remove_by_key(&mut self.rows, key, |row| row.key)
    }

    pub(crate) fn remove_all(&mut self, keys: &[EntityUuid]) -> Vec<BrainRow<B>> {
        self.rows
            .extract_if(.., |row| keys.binary_search(&row.key).is_ok())
            .collect()
    }

    pub(crate) fn insert_all(&mut self, entries: Vec<BrainRow<B>>) {
        self.rows.extend(entries);
        self.rows.sort_by_key(|row| row.key);
    }

    pub(crate) fn position(&self, mob: EntityId) -> Option<usize> {
        self.rows.iter().position(|row| row.mob == mob)
    }
}
