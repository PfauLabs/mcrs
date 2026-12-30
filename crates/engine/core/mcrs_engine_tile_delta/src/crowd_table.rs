use std::mem;

use bytes::{Bytes, BytesMut};
use hashbrown::HashMap;
use mcrs_minecraft_entity_key::{EntityId, mix};

use crate::row_batch::{RowBatch, RowTable};

const PARTS: usize = 5;

const FILTER_WORDS: usize = 64;

const UPDATE_INTERVAL: u64 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Update,
    Signals,
    State,
    LastSignals,
    Removal,
}

impl Part {
    const fn index(self) -> usize {
        match self {
            Self::Update => 0,
            Self::Signals => 1,
            Self::State => 2,
            Self::LastSignals => 3,
            Self::Removal => 4,
        }
    }
}

#[inline]
#[must_use]
pub fn is_update_due(subject: EntityId, tick: u64) -> bool {
    tick.wrapping_add(mix(u64::from(subject.0)))
        .is_multiple_of(UPDATE_INTERVAL)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EntityChange {
    #[default]
    Same,
    Renewed,
    Gone,
}

#[derive(Debug)]
pub struct CrowdTable {
    records: RowTable,
    rows: HashMap<EntityId, CrowdRow>,
    spawns: HashMap<EntityId, Bytes>,
    changed_entities: Vec<EntityId>,
    news: [u64; FILTER_WORDS],
}

#[derive(Clone, Copy, Debug, Default)]
pub struct CrowdRow {
    parts: [Option<u32>; PARTS],
    change: EntityChange,
}

impl CrowdRow {
    #[must_use]
    pub fn part(&self, part: Part) -> Option<u32> {
        self.parts.get(part.index()).copied().flatten()
    }
}

impl Default for CrowdTable {
    fn default() -> Self {
        Self {
            records: RowTable::default(),
            rows: HashMap::new(),
            spawns: HashMap::new(),
            changed_entities: Vec::new(),
            news: [0; FILTER_WORDS],
        }
    }
}

impl CrowdTable {
    pub fn clear(&mut self) {
        self.rows.clear();
        self.spawns.clear();
        self.changed_entities.clear();
        self.news = [0; FILTER_WORDS];
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    pub fn write(&mut self, subject: EntityId, part: Part, write: impl FnOnce(&mut BytesMut)) {
        let Some(number) = self.records.push(write) else {
            return;
        };
        if self.records.row(number).is_empty() {
            return;
        }
        if matches!(part, Part::Signals | Part::State) {
            self.note(subject);
        }
        let row = self.rows.entry(subject).or_default();
        if let Some(slot) = row.parts.get_mut(part.index()) {
            *slot = Some(number);
        }
    }

    pub fn change_entity(&mut self, subject: EntityId, change: EntityChange) {
        self.note(subject);
        let row = self.rows.entry(subject).or_default();
        if row.change == EntityChange::Same {
            self.changed_entities.push(subject);
        }
        row.change = change;
    }

    #[must_use]
    pub fn changed_entities(&self) -> &[EntityId] {
        &self.changed_entities
    }

    #[must_use]
    pub fn pick(&self, subject: EntityId, part: Part) -> Option<u32> {
        self.row(subject)?.part(part)
    }

    #[must_use]
    pub fn part(&self, subject: EntityId, part: Part) -> &[u8] {
        self.pick(subject, part)
            .map(|number| self.records.row(number))
            .unwrap_or_default()
    }

    #[must_use]
    pub fn change(&self, subject: EntityId) -> EntityChange {
        self.rows
            .get(&subject)
            .map_or(EntityChange::Same, |row| row.change)
    }

    pub fn put_spawn(&mut self, subject: EntityId, bundle: Bytes) {
        self.spawns.insert(subject, bundle);
    }

    #[must_use]
    pub fn spawn(&self, subject: EntityId) -> Option<&Bytes> {
        self.spawns.get(&subject)
    }

    #[inline]
    #[must_use]
    pub fn may_have_news(&self, subject: EntityId) -> bool {
        let (word, bit) = filter_slot(subject);
        self.news.get(word).is_some_and(|bits| bits & bit != 0)
    }

    #[must_use]
    pub fn row(&self, subject: EntityId) -> Option<&CrowdRow> {
        self.rows.get(&subject)
    }

    pub fn take_batch(&mut self, picks: &mut Vec<u32>) -> RowBatch {
        for row in self.rows.values_mut() {
            row.parts = [None; PARTS];
        }
        if picks.is_empty() {
            self.records.clear();
            return RowBatch::default();
        }
        let next = RowTable::with_capacity(
            with_slack(self.records.rows().len()),
            with_slack(self.records.records().len()),
        );
        let next_picks = Vec::with_capacity(with_slack(picks.len()));
        RowBatch {
            table: mem::replace(&mut self.records, next),
            picks: mem::replace(picks, next_picks),
        }
    }

    fn note(&mut self, subject: EntityId) {
        let (word, bit) = filter_slot(subject);
        if let Some(bits) = self.news.get_mut(word) {
            *bits |= bit;
        }
    }
}

fn with_slack(len: usize) -> usize {
    len.saturating_add(len / 4)
}

#[inline]
fn filter_slot(subject: EntityId) -> (usize, u64) {
    let hash = mix(u64::from(subject.0)) >> 32;
    (
        (hash >> 6) as usize % FILTER_WORDS,
        1 << (hash & u64::from(u64::BITS - 1)),
    )
}
