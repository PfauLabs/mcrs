use std::mem;
use std::vec::Drain;

use bevy_ecs::component::Component;
use mcrs_engine_cell::CellId;
use mcrs_minecraft_engine_bus::PlayerView;
use mcrs_minecraft_engine_columns::{ForeignViews, GenerationPin, GenerationWant};
use mcrs_minecraft_engine_session::ChunkTrackingView;
use mcrs_voxel::ColumnPos;
use rustc_hash::FxHashMap;

#[derive(Component, Debug, Default)]
pub struct ColumnRequests {
    askers: FxHashMap<ColumnPos, Askers>,
    wanted: Vec<GenerationWant>,
    views: ForeignViews,
    views_changed: bool,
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

    pub fn take_changed_views(&mut self) -> Option<impl Iterator<Item = ChunkTrackingView> + '_> {
        mem::take(&mut self.views_changed).then(|| self.views.views())
    }

    pub(crate) fn ask(&mut self, cell: CellId, column: ColumnPos, pin: GenerationPin) {
        let askers = self.askers.entry(column).or_insert(Askers {
            cells: Vec::new(),
            pin,
        });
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

    pub(crate) fn take_askers(&mut self, column: ColumnPos) -> Option<Vec<CellId>> {
        self.askers.remove(&column).map(|askers| askers.cells)
    }
}
