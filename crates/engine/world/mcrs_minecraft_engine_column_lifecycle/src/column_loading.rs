use std::iter::once;
use std::ops::RangeInclusive;

use bevy_ecs::prelude::Component;
use indexmap::IndexSet;
use mcrs_voxel::{ColumnPos, SectionPos};
use rustc_hash::{FxBuildHasher, FxHashSet};

use crate::column_ticket::{ColumnCoverage, CoverageChange};
use crate::coverage::Coverage;
use crate::pending_spawn::PendingSpawn;

pub const LOADING_RINGS: i32 = 2;

const LIT_RINGS: i32 = LOADING_RINGS - 1;

#[derive(Component, Debug)]
pub struct ColumnLoading {
    tickets: Coverage<ColumnPos>,
    lit: Coverage<ColumnPos>,
    covered: Coverage<ColumnPos>,
    section_y: RangeInclusive<i32>,
    pending_spawn: IndexSet<SectionPos, FxBuildHasher>,
    pending_release: FxHashSet<SectionPos>,
}

impl ColumnLoading {
    pub fn bounded(section_y: RangeInclusive<i32>) -> Self {
        Self {
            tickets: Coverage::default(),
            lit: Coverage::default(),
            covered: Coverage::default(),
            section_y,
            pending_spawn: IndexSet::default(),
            pending_release: FxHashSet::default(),
        }
    }

    #[must_use]
    pub fn with_tickets(mut self, columns: impl IntoIterator<Item = ColumnPos>) -> Self {
        for column in columns {
            self.add_ticket(column, |_| {});
        }
        self
    }

    pub(crate) fn add_ticket(
        &mut self,
        column: ColumnPos,
        mut coverage: impl FnMut(ColumnCoverage),
    ) {
        let Self {
            tickets,
            lit,
            covered,
            section_y,
            pending_spawn,
            pending_release,
        } = self;
        tickets.raise(once(column), |column| {
            lit.raise(column.square(LIT_RINGS), |_| {});
            covered.raise(column.square(LOADING_RINGS), |loaded| {
                coverage(ColumnCoverage {
                    column: loaded,
                    change: CoverageChange::Entered,
                });
                for pos in sections_of(loaded, section_y) {
                    pending_release.remove(&pos);
                    pending_spawn.insert(pos);
                }
            });
        });
    }

    pub(crate) fn remove_ticket(
        &mut self,
        column: ColumnPos,
        mut coverage: impl FnMut(ColumnCoverage),
    ) {
        let Self {
            tickets,
            lit,
            covered,
            section_y,
            pending_spawn,
            pending_release,
        } = self;
        tickets.lower(
            once(column),
            |ticket| {
                lit.lower(
                    ticket.square(LIT_RINGS),
                    |unlit| {
                        coverage(ColumnCoverage {
                            column: unlit,
                            change: CoverageChange::Unlit,
                        });
                    },
                    |column| {
                        tracing::error!(
                            ?column,
                            ?ticket,
                            "lowered a lit column that was never raised"
                        );
                    },
                );
                covered.lower(
                    ticket.square(LOADING_RINGS),
                    |unloaded| {
                        coverage(ColumnCoverage {
                            column: unloaded,
                            change: CoverageChange::Left,
                        });
                        for pos in sections_of(unloaded, section_y) {
                            pending_spawn.swap_remove(&pos);
                            pending_release.insert(pos);
                        }
                    },
                    |column| {
                        tracing::error!(
                            ?column,
                            ?ticket,
                            "lowered a covered column that was never raised"
                        );
                    },
                );
            },
            |column| tracing::error!(?column, "removed a ticket that was never added"),
        );
    }

    pub fn is_column_loaded(&self, column: ColumnPos) -> bool {
        self.covered.contains(column)
    }

    pub fn loaded_columns(&self) -> impl Iterator<Item = ColumnPos> + '_ {
        self.covered.iter()
    }

    pub fn lights(&self, column: ColumnPos) -> bool {
        self.lit.contains(column)
    }

    pub fn is_loaded(&self, pos: SectionPos) -> bool {
        is_loaded(&self.covered, &self.section_y, pos)
    }

    #[must_use]
    pub fn section_y(&self) -> &RangeInclusive<i32> {
        &self.section_y
    }

    pub fn requeue(&mut self, pos: SectionPos) {
        self.pending_spawn.insert(pos);
    }

    #[must_use]
    pub fn has_pending_spawns(&self) -> bool {
        !self.pending_spawn.is_empty()
    }

    pub fn take_nearest(
        &mut self,
        centers: &[SectionPos],
        limit: usize,
        taken: &mut Vec<PendingSpawn>,
    ) {
        taken.clear();
        taken.extend(
            self.pending_spawn
                .iter()
                .map(|&pos| PendingSpawn::nearest(pos, centers)),
        );
        taken.sort_unstable_by_key(PendingSpawn::distance_sq);
        taken.truncate(limit);
        for pending in taken.iter() {
            self.pending_spawn.swap_remove(&pending.pos());
        }
    }

    pub(crate) fn has_release_work(&self) -> bool {
        !self.pending_release.is_empty()
    }

    pub(crate) fn release(&mut self, mut keep: impl FnMut(SectionPos) -> bool) {
        let Self {
            covered,
            section_y,
            pending_release,
            ..
        } = self;
        pending_release.retain(|&pos| !is_loaded(covered, section_y, pos) && keep(pos));
    }
}

fn is_loaded(
    covered: &Coverage<ColumnPos>,
    section_y: &RangeInclusive<i32>,
    pos: SectionPos,
) -> bool {
    section_y.contains(&pos.y) && covered.contains(ColumnPos::new(pos.x, pos.z))
}

fn sections_of(
    column: ColumnPos,
    section_y: &RangeInclusive<i32>,
) -> impl Iterator<Item = SectionPos> + use<> {
    section_y
        .clone()
        .map(move |y| SectionPos::new(column.x, y, column.z))
}
