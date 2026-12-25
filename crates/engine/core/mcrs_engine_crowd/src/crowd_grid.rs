use alloc::vec::Vec;
use core::iter;
use core::mem;

use hashbrown::HashMap;
use mcrs_minecraft_entity_key::{EntityId, floor_by_truncation};

const CELL_WIDTH: f64 = 4.0;

#[derive(Debug, Default)]
pub struct CrowdGrid {
    homes: HashMap<EntityId, Home>,
    cells: HashMap<CellKey, Vec<Placed>>,
    spare: Vec<Vec<Placed>>,
}

#[derive(Clone, Copy, Debug)]
struct Home {
    cell: CellKey,
    slot: usize,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Placed {
    pub(crate) subject: EntityId,
    pub(crate) position: [f64; 3],
}

impl CrowdGrid {
    pub fn place(&mut self, subject: EntityId, position: [f64; 3]) {
        let cell = CellKey::at(position);
        if let Some(home) = self.homes.get(&subject).copied() {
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
        self.homes.insert(subject, Home { cell, slot });
    }

    pub fn remove(&mut self, subject: EntityId) -> bool {
        let Some(home) = self.homes.remove(&subject) else {
            return false;
        };
        self.vacate(home);
        true
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.homes.len()
    }

    pub(crate) fn position(&self, subject: EntityId) -> Option<[f64; 3]> {
        let home = self.homes.get(&subject)?;
        let entry = self.cells.get(&home.cell)?.get(home.slot)?;
        Some(entry.position)
    }

    pub(crate) fn ring(&self, center: CellKey, radius: i32) -> impl Iterator<Item = &[Placed]> {
        center
            .ring(radius)
            .filter_map(|cell| self.cells.get(&cell).map(Vec::as_slice))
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
pub(crate) struct CellKey {
    x: i32,
    z: i32,
}

impl CellKey {
    pub(crate) fn at([x, _, z]: [f64; 3]) -> Self {
        Self {
            x: floor_by_truncation(x / CELL_WIDTH),
            z: floor_by_truncation(z / CELL_WIDTH),
        }
    }

    pub(crate) fn clearance(self, radius: i32, [x, _, z]: [f64; 3]) -> f64 {
        let radius = f64::from(radius);
        let axis = |value: f64, index: i32| {
            let low = (f64::from(index) - radius) * CELL_WIDTH;
            let high = (f64::from(index) + radius + 1.0) * CELL_WIDTH;
            (value - low).min(high - value)
        };
        axis(x, self.x).min(axis(z, self.z)).max(0.0)
    }

    fn ring(self, radius: i32) -> impl Iterator<Item = Self> {
        let center = (radius == 0).then_some([0, 0]);
        let sides = (-radius..radius).flat_map(move |step| {
            [
                [step, -radius],
                [radius, step],
                [-step, radius],
                [-radius, -step],
            ]
        });
        iter::chain(center, sides).filter_map(move |[x, z]| {
            Some(Self {
                x: self.x.checked_add(x)?,
                z: self.z.checked_add(z)?,
            })
        })
    }
}
