use bytes::Bytes;
use mcrs_engine_crowd::{Chooser, CrowdGrid, Limits, ShownSet, Viewpoint};
use mcrs_engine_tile_delta::{Body, CrowdTable, Part, ViewerId};
use mcrs_minecraft_entity_key::{EntityId, mix};

const PLAN_INTERVAL: u64 = 10;

const FILL_INTERVAL: u64 = 2;

const REPLAN_DISTANCE: f64 = 8.0;

const FIRST_GAINS: usize = 64;

const FILL_GAINS: usize = 8;

const STEADY_GAINS: usize = 2;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Crowd<'a> {
    pub(crate) grid: &'a CrowdGrid,
    pub(crate) table: &'a CrowdTable,
    pub(crate) limits: Limits,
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
    rest: Rest,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Rest {
    Nobody,
    Some,
    Many,
}

impl CrowdView {
    #[cfg(test)]
    pub(crate) fn shown(&self) -> &ShownSet {
        &self.shown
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

    pub(crate) fn settle_bodies(&mut self, table: &CrowdTable) {
        self.forget_changes();
        let Self {
            shown,
            dropped,
            gained,
            ..
        } = self;
        let changed = table.changed_bodies();
        if changed.len() < shown.as_slice().len() / 8 {
            for &subject in changed {
                match table.body(subject) {
                    Body::Gone if shown.remove(subject) => dropped.push(subject),
                    Body::Renewed if shown.restart(subject) => gained.push(subject),
                    Body::Same | Body::Gone | Body::Renewed => {}
                }
            }
        } else if !changed.is_empty() {
            shown.retain(|subject| {
                if !table.may_have_news(subject) {
                    return true;
                }
                match table.body(subject) {
                    Body::Same => true,
                    Body::Gone => {
                        dropped.push(subject);
                        false
                    }
                    Body::Renewed => {
                        gained.push(subject);
                        true
                    }
                }
            });
            for &subject in gained.iter() {
                shown.restart(subject);
            }
        }
        dropped.extend_from_slice(gained);
    }

    pub(crate) fn plan_if_due(
        &mut self,
        viewer: ViewerId,
        crowd: Crowd<'_>,
        viewpoint: Viewpoint,
        pace: Pace,
        chooser: &mut Chooser,
    ) {
        if !self.is_due(viewer, crowd, viewpoint, pace) {
            return;
        }
        let max_gains = match pace {
            Pace::Behind => 0,
            Pace::Normal => self.max_gains(crowd),
        };
        chooser.choose(
            crowd.grid,
            viewpoint,
            crowd.limits,
            max_gains,
            &mut self.shown,
        );
        for &subject in chooser.dropped() {
            match self.gained.iter().position(|&gained| gained == subject) {
                Some(renewed) => {
                    self.gained.swap_remove(renewed);
                }
                None => self.dropped.push(subject),
            }
        }
        self.gained
            .extend(chooser.gained().iter().map(|shown| shown.subject));
        let rest = if chooser.gained().len() < max_gains {
            Rest::Nobody
        } else if self.is_filling(crowd.limits) {
            Rest::Many
        } else {
            Rest::Some
        };
        self.last = Some(Plan {
            tick: crowd.tick,
            revision: crowd.revision,
            viewpoint,
            rest,
        });
    }

    fn is_due(&self, viewer: ViewerId, crowd: Crowd<'_>, viewpoint: Viewpoint, pace: Pace) -> bool {
        let Some(last) = self.last else {
            return true;
        };
        let is_new_place = viewpoint.own != last.viewpoint.own
            || viewpoint.reach != last.viewpoint.reach
            || distance(viewpoint.position, last.viewpoint.position) > REPLAN_DISTANCE;
        let is_respawned = || {
            viewpoint
                .own
                .is_some_and(|own| crowd.table.body(own) == Body::Renewed)
        };
        if is_new_place || is_respawned() {
            return true;
        }
        if last.rest == Rest::Many
            && pace == Pace::Normal
            && crowd.tick.wrapping_sub(last.tick) >= FILL_INTERVAL
        {
            return true;
        }
        let is_stale = last.rest != Rest::Nobody
            || crowd.revision != last.revision
            || viewpoint != last.viewpoint;
        let is_small = crowd.grid.len() <= crowd.limits.full_rate;
        let turn = crowd.tick.wrapping_add(mix(viewer.0));
        is_stale && (is_small || turn.is_multiple_of(PLAN_INTERVAL))
    }

    fn max_gains(&self, crowd: Crowd<'_>) -> usize {
        let Some(last) = self.last else {
            return FIRST_GAINS;
        };
        let each_tick = if self.is_filling(crowd.limits) {
            FILL_GAINS
        } else {
            STEADY_GAINS
        };
        let ticks = crowd.tick.wrapping_sub(last.tick).clamp(1, PLAN_INTERVAL);
        each_tick.saturating_mul(ticks as usize)
    }

    fn is_filling(&self, limits: Limits) -> bool {
        self.shown.as_slice().len().saturating_mul(4) < limits.shown.saturating_mul(3)
    }

    pub(crate) fn append_news(&mut self, table: &CrowdTable, tick: u64, bytes: &mut Vec<u8>) {
        for &subject in &self.dropped {
            bytes.extend_from_slice(table.part(subject, Part::LastSignals));
        }
        self.append_removals(table, bytes);
        if table.is_empty() {
            return;
        }
        self.gained.sort_unstable();
        let mut gained = self.gained.iter().peekable();
        self.shown.advance(tick, |subject, band| {
            if gained.next_if_eq(&&subject).is_some() {
                return;
            }
            let is_due = band.is_due(subject, tick);
            let is_told = table.may_have_news(subject);
            if !is_due && !is_told {
                return;
            }
            let Some(row) = table.row(subject) else {
                return;
            };
            if is_due {
                bytes.extend_from_slice(row.part(Part::Update(band)));
            }
            if is_told {
                bytes.extend_from_slice(row.part(Part::Signals));
                bytes.extend_from_slice(row.part(Part::State));
            }
        });
    }

    pub(crate) fn append_removals(&self, table: &CrowdTable, bytes: &mut Vec<u8>) {
        for &subject in &self.dropped {
            bytes.extend_from_slice(table.part(subject, Part::Removal));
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

    pub(crate) fn append_first_signals(&self, table: &CrowdTable, bytes: &mut Vec<u8>) {
        for &subject in &self.gained {
            bytes.extend_from_slice(table.part(subject, Part::Signals));
        }
    }
}

fn distance([x, y, z]: [f64; 3], [from_x, from_y, from_z]: [f64; 3]) -> f64 {
    (x - from_x).hypot(y - from_y).hypot(z - from_z)
}
