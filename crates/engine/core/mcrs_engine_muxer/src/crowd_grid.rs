use std::mem;

use hashbrown::HashMap;
use mcrs_minecraft_entity_key::{EntityId, floor_by_truncation};

const CELL_WIDTH: f64 = 4.0;

#[derive(Debug, Default)]
pub(crate) struct CrowdGrid {
    homes: HashMap<EntityId, Home>,
    cells: HashMap<CellKey, Vec<Placed>>,
    spare: Vec<Vec<Placed>>,
}

#[derive(Clone, Copy, Debug)]
struct Home {
    cell: CellKey,
    slot: usize,
    position: [f64; 3],
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Placed {
    pub(crate) subject: EntityId,
    pub(crate) position: [f64; 3],
}

impl CrowdGrid {
    pub(crate) fn place(&mut self, subject: EntityId, position: [f64; 3]) {
        let cell = CellKey::at(position);
        if let Some(home) = self.homes.get_mut(&subject) {
            home.position = position;
            let home = *home;
            if home.cell == cell {
                let entries = self.cells.get_mut(&cell);
                if let Some(entry) = entries.and_then(|entries| entries.get_mut(home.slot)) {
                    entry.position = position;
                }
                return;
            }
            self.vacate(home);
        }
        let entries = self
            .cells
            .entry(cell)
            .or_insert_with(|| self.spare.pop().unwrap_or_default());
        let slot = entries.len();
        entries.push(Placed { subject, position });
        let home = Home {
            cell,
            slot,
            position,
        };
        self.homes.insert(subject, home);
    }

    pub(crate) fn remove(&mut self, subject: EntityId) -> bool {
        let Some(home) = self.homes.remove(&subject) else {
            return false;
        };
        self.vacate(home);
        true
    }

    pub(crate) fn len(&self) -> usize {
        self.homes.len()
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.homes.is_empty()
    }

    pub(crate) fn position(&self, subject: EntityId) -> Option<[f64; 3]> {
        self.homes.get(&subject).map(|home| home.position)
    }

    pub(crate) fn visit_near(&self, [x, y, z]: [f64; 3], reach: f64, visit: impl FnMut(&Placed)) {
        let low = CellKey::at([x - reach, y, z - reach]);
        let high = CellKey::at([x + reach, y, z + reach]);
        let span = |low: i32, high: i32| u64::from(high.abs_diff(low)).saturating_add(1);
        let square = span(low.x, high.x).saturating_mul(span(low.z, high.z));
        if square <= self.cells.len() as u64 {
            (low.x..=high.x)
                .flat_map(|x| (low.z..=high.z).map(move |z| CellKey { x, z }))
                .filter_map(|cell| self.cells.get(&cell))
                .flatten()
                .for_each(visit);
        } else {
            self.cells.values().flatten().for_each(visit);
        }
    }

    fn vacate(&mut self, home: Home) {
        let Some(entries) = self.cells.get_mut(&home.cell) else {
            return;
        };
        let Some(last) = entries.pop() else {
            return;
        };
        if let Some(hole) = entries.get_mut(home.slot) {
            *hole = last;
            if let Some(moved) = self.homes.get_mut(&last.subject) {
                moved.slot = home.slot;
            }
        }
        if entries.is_empty() {
            self.spare.push(mem::take(entries));
            self.cells.remove(&home.cell);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct CellKey {
    x: i32,
    z: i32,
}

impl CellKey {
    fn at([x, _, z]: [f64; 3]) -> Self {
        Self {
            x: floor_by_truncation(x / CELL_WIDTH),
            z: floor_by_truncation(z / CELL_WIDTH),
        }
    }
}
