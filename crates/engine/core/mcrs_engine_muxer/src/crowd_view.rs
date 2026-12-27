use bytes::Bytes;
use mcrs_engine_tile_delta::{EntityChange, CrowdTable, Part, ViewerId, is_update_due};
use mcrs_minecraft_entity_key::{EntityId, mix};

use crate::crowd_grid::CrowdGrid;
use crate::shown_set::{ShownSet, Viewpoint};

const SMALL_WORLD: usize = 128 * 128;

const PLAN_INTERVAL: u64 = 10;

const CATCH_UP_INTERVAL: u64 = 2;

const REPLAN_DISTANCE: f64 = 8.0;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Crowd<'a> {
    pub(crate) grid: &'a CrowdGrid,
    pub(crate) table: &'a CrowdTable,
    pub(crate) viewers: usize,
    pub(crate) revision: u64,
    pub(crate) tick: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Pace {
    Behind,
    Normal,
}

#[derive(Debug, Default)]
pub(crate) struct CrowdView {
    shown: ShownSet,
    dropped: Vec<EntityId>,
    gained: Vec<EntityId>,
    last: Option<Plan>,
}

#[derive(Clone, Copy, Debug)]
struct Plan {
    tick: u64,
    revision: u64,
    viewpoint: Viewpoint,
    pace: Pace,
}

impl Plan {
    fn is_elsewhere(&self, viewpoint: Viewpoint) -> bool {
        viewpoint.own != self.viewpoint.own
            || viewpoint.reach != self.viewpoint.reach
            || distance(viewpoint.position, self.viewpoint.position) > REPLAN_DISTANCE
    }
}

impl CrowdView {
    #[cfg(test)]
    pub(crate) fn shown(&self) -> &[EntityId] {
        self.shown.as_slice()
    }

    pub(crate) fn dropped(&self) -> &[EntityId] {
        &self.dropped
    }

    pub(crate) fn gained(&self) -> &[EntityId] {
        &self.gained
    }

    pub(crate) fn forget_changes(&mut self) {
        self.dropped.clear();
        self.gained.clear();
    }

    pub(crate) fn settle_entities(&mut self, table: &CrowdTable) {
        self.forget_changes();
        let Self {
            shown,
            dropped,
            gained,
            ..
        } = self;
        let changed = table.changed_entities();
        if changed.len() < shown.as_slice().len() / 8 {
            for &subject in changed {
                match table.change(subject) {
                    EntityChange::Gone if shown.remove(subject) => dropped.push(subject),
                    EntityChange::Renewed if shown.contains(subject) => gained.push(subject),
                    EntityChange::Same | EntityChange::Gone | EntityChange::Renewed => {}
                }
            }
        } else if !changed.is_empty() {
            shown.retain(|subject| {
                if !table.may_have_news(subject) {
                    return true;
                }
                match table.change(subject) {
                    EntityChange::Same => true,
                    EntityChange::Gone => {
                        dropped.push(subject);
                        false
                    }
                    EntityChange::Renewed => {
                        gained.push(subject);
                        true
                    }
                }
            });
        }
        dropped.extend_from_slice(gained);
    }

    pub(crate) fn plan_if_due(
        &mut self,
        viewer: ViewerId,
        crowd: Crowd<'_>,
        viewpoint: Viewpoint,
        pace: Pace,
    ) {
        if !self.is_due(viewer, crowd, viewpoint, pace) {
            return;
        }
        let Self {
            shown,
            dropped,
            gained,
            ..
        } = self;
        shown.drop_out_of_reach(crowd.grid, viewpoint, |subject| {
            let renewed = gained.len();
            gained.retain(|&gained| gained != subject);
            if gained.len() == renewed {
                dropped.push(subject);
            }
        });
        if pace == Pace::Normal {
            shown.gain_in_reach(crowd.grid, viewpoint, gained);
        }
        self.last = Some(Plan {
            tick: crowd.tick,
            revision: crowd.revision,
            viewpoint,
            pace,
        });
    }

    fn is_due(&self, viewer: ViewerId, crowd: Crowd<'_>, viewpoint: Viewpoint, pace: Pace) -> bool {
        let Some(last) = self.last else {
            return true;
        };
        let is_respawned = || {
            viewpoint
                .own
                .is_some_and(|own| crowd.table.change(own) == EntityChange::Renewed)
        };
        if last.is_elsewhere(viewpoint) || is_respawned() {
            return true;
        }
        if last.pace == Pace::Behind
            && pace == Pace::Normal
            && crowd.tick.wrapping_sub(last.tick) >= CATCH_UP_INTERVAL
        {
            return true;
        }
        let is_stale = last.pace == Pace::Behind
            || crowd.revision != last.revision
            || viewpoint != last.viewpoint;
        let is_small = crowd.viewers.saturating_mul(crowd.grid.len()) <= SMALL_WORLD;
        let turn = crowd.tick.wrapping_add(mix(u64::from(viewer.0)));
        is_stale && (is_small || turn.is_multiple_of(PLAN_INTERVAL))
    }

    pub(crate) fn append_news(&mut self, table: &CrowdTable, tick: u64, picks: &mut Vec<u32>) {
        for &subject in &self.dropped {
            picks.extend(table.pick(subject, Part::LastSignals));
        }
        self.append_removals(table, picks);
        if table.is_empty() {
            return;
        }
        self.gained.sort_unstable();
        let mut gained = self.gained.iter().peekable();
        for &subject in self.shown.as_slice() {
            if gained.next_if_eq(&&subject).is_some() {
                continue;
            }
            let is_due = is_update_due(subject, tick);
            let is_told = table.may_have_news(subject);
            if !is_due && !is_told {
                continue;
            }
            let Some(row) = table.row(subject) else {
                continue;
            };
            if is_due {
                picks.extend(row.part(Part::Update));
            }
            if is_told {
                picks.extend(row.part(Part::Signals));
                picks.extend(row.part(Part::State));
            }
        }
    }

    pub(crate) fn append_removals(&self, table: &CrowdTable, picks: &mut Vec<u32>) {
        for &subject in &self.dropped {
            picks.extend(table.pick(subject, Part::Removal));
        }
    }

    pub(crate) fn append_spawns(&self, table: &CrowdTable, chunks: &mut Vec<Bytes>) {
        chunks.extend(
            self.gained
                .iter()
                .filter_map(|&subject| table.spawn(subject))
                .cloned(),
        );
    }

    pub(crate) fn append_first_signals(&self, table: &CrowdTable, picks: &mut Vec<u32>) {
        for &subject in &self.gained {
            picks.extend(table.pick(subject, Part::Signals));
        }
    }
}

fn distance([x, y, z]: [f64; 3], [from_x, from_y, from_z]: [f64; 3]) -> f64 {
    (x - from_x).hypot(y - from_y).hypot(z - from_z)
}
