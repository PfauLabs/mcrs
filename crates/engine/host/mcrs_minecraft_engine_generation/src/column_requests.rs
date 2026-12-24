use std::collections::BTreeMap;
use std::collections::hash_map::Entry;
use std::mem;
use std::vec::Drain;

use bevy_ecs::component::Component;
use mcrs_engine_cell::CellId;
use mcrs_minecraft_engine_bus::PlayerView;
use mcrs_minecraft_engine_column_lifecycle::ColumnCoverage;
use mcrs_minecraft_engine_columns::{ForeignViews, GenerationPin, GenerationWant, WantKind};
use mcrs_minecraft_engine_session::ChunkTrackingView;
use mcrs_voxel::ColumnPos;
use rustc_hash::FxHashMap;

#[derive(Component, Debug, Default)]
pub struct ColumnRequests {
    askers: FxHashMap<ColumnPos, Askers>,
    wanted: Vec<GenerationWant>,
    views: ForeignViews,
    views_changed: bool,
    centres: BTreeMap<CellId, Vec<ColumnPos>>,
    centres_changed: bool,
    coverage: Vec<ColumnCoverage>,
}

#[derive(Debug)]
struct Askers {
    cells: Vec<CellId>,
    pin: GenerationPin,
}

impl ColumnRequests {
    pub fn take_wanted(&mut self) -> Drain<'_, GenerationWant> {
        self.wanted.drain(..)
    }

    pub fn take_changed_interest(&mut self) -> Option<Vec<ColumnCoverage>> {
        let changed = mem::take(&mut self.views_changed) || !self.coverage.is_empty();
        changed.then(|| mem::take(&mut self.coverage))
    }

    pub fn views(&self) -> impl Iterator<Item = ChunkTrackingView> + '_ {
        self.views.views()
    }

    pub fn take_changed_centres(&mut self) -> Option<impl Iterator<Item = ColumnPos> + '_> {
        mem::take(&mut self.centres_changed).then(|| self.centres.values().flatten().copied())
    }

    pub(crate) fn ask(
        &mut self,
        cell: CellId,
        column: ColumnPos,
        pin: GenerationPin,
        kind: WantKind,
    ) {
        let askers = match (kind, self.askers.entry(column)) {
            (WantKind::IfMissing, entry) => entry.or_insert(Askers {
                cells: Vec::new(),
                pin,
            }),
            (WantKind::PinRaise, Entry::Occupied(occupied))
                if occupied.get().cells.contains(&cell) =>
            {
                occupied.into_mut()
            }
            (WantKind::PinRaise, _) => return,
        };
        if askers.cells.is_empty() || pin > askers.pin {
            askers.pin = askers.pin.max(pin);
            self.wanted.push(GenerationWant { column, pin });
        }
        if !askers.cells.contains(&cell) {
            askers.cells.push(cell);
        }
    }

    pub(crate) fn apply_view(&mut self, view: PlayerView) {
        self.views_changed |= self.views.apply(view);
    }

    pub(crate) fn set_centres(&mut self, cell: CellId, centres: Vec<ColumnPos>) {
        self.centres.insert(cell, centres);
        self.centres_changed = true;
    }

    pub(crate) fn apply_coverage(&mut self, coverage: impl Iterator<Item = ColumnCoverage>) {
        self.coverage.clear();
        self.coverage.extend(coverage);
    }

    pub(crate) fn take_askers(&mut self, column: ColumnPos) -> Option<Vec<CellId>> {
        self.askers.remove(&column).map(|askers| askers.cells)
    }
}
