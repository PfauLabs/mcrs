use std::collections::hash_map::Entry;
use std::mem;

use bevy_ecs::component::Component;
use mcrs_minecraft_engine_bus::PlayerView;
use mcrs_minecraft_engine_column_lifecycle::ColumnCoverage;
use mcrs_minecraft_engine_columns::{ForeignViews, GenerationPin, GenerationWant, WantKind};
use mcrs_minecraft_engine_session::ChunkTrackingView;
use mcrs_voxel::ColumnPos;
use rustc_hash::FxHashMap;

#[derive(Component, Debug, Default)]
pub struct ColumnRequests {
    asked: FxHashMap<ColumnPos, GenerationPin>,
    wanted: Vec<(GenerationWant, Ask)>,
    views: ForeignViews,
    views_changed: bool,
    centres: Vec<ColumnPos>,
    centres_changed: bool,
    coverage: Vec<ColumnCoverage>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ask {
    First,
    Raised,
}

impl ColumnRequests {
    pub fn take_wanted(&mut self) -> impl Iterator<Item = GenerationWant> + '_ {
        self.wanted.drain(..).map(|(want, _)| want)
    }

    pub(crate) fn take_new_columns(&mut self) -> impl Iterator<Item = ColumnPos> + '_ {
        self.wanted
            .drain(..)
            .filter(|(_, ask)| *ask == Ask::First)
            .map(|(want, _)| want.column)
    }

    pub fn take_changed_interest(&mut self) -> Option<Vec<ColumnCoverage>> {
        let changed = mem::take(&mut self.views_changed) || !self.coverage.is_empty();
        changed.then(|| mem::take(&mut self.coverage))
    }

    pub fn views(&self) -> impl Iterator<Item = ChunkTrackingView> + '_ {
        self.views.views()
    }

    pub fn take_changed_centres(&mut self) -> Option<impl Iterator<Item = ColumnPos> + '_> {
        mem::take(&mut self.centres_changed).then(|| self.centres.iter().copied())
    }

    pub(crate) fn ask(&mut self, column: ColumnPos, pin: GenerationPin, kind: WantKind) {
        let ask = match self.asked.entry(column) {
            Entry::Occupied(mut asked) if pin > *asked.get() => {
                asked.insert(pin);
                Ask::Raised
            }
            Entry::Vacant(vacant) if kind == WantKind::IfMissing => {
                vacant.insert(pin);
                Ask::First
            }
            _ => return,
        };
        self.wanted.push((GenerationWant { column, pin }, ask));
    }

    pub(crate) fn apply_view(&mut self, view: PlayerView) {
        self.views_changed |= self.views.apply(view);
    }

    pub(crate) fn set_centres(&mut self, centres: Vec<ColumnPos>) {
        self.centres = centres;
        self.centres_changed = true;
    }

    pub(crate) fn apply_coverage(&mut self, coverage: impl Iterator<Item = ColumnCoverage>) {
        self.coverage.clear();
        self.coverage.extend(coverage);
    }

    pub(crate) fn forget_ask(&mut self, column: ColumnPos) -> Option<GenerationPin> {
        self.asked.remove(&column)
    }
}
