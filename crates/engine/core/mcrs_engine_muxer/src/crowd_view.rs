use bytes::Bytes;
use mcrs_engine_crowd::{Chooser, CrowdGrid, Limits, ShownSet, Viewpoint};
use mcrs_engine_tile_delta::{Body, CrowdTable, Part, ViewerId};
use mcrs_minecraft_entity_key::{EntityId, mix};

const SMALL_WORLD: usize = 128 * 128;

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
    pub(crate) limits: Option<Limits>,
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
    rest: Rest,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Rest {
    Nobody,
    Some,
    Many,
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
        let rest = match crowd.limits {
            Some(limits) => self.show_nearest(crowd, limits, viewpoint, pace, chooser),
            None => self.show_all(crowd, viewpoint, pace, chooser),
        };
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
        self.last = Some(Plan {
            tick: crowd.tick,
            revision: crowd.revision,
            viewpoint,
            rest,
        });
    }

    fn show_nearest(
        &mut self,
        crowd: Crowd<'_>,
        limits: Limits,
        viewpoint: Viewpoint,
        pace: Pace,
        chooser: &mut Chooser,
    ) -> Rest {
        let max_gains = match pace {
            Pace::Behind => 0,
            Pace::Normal => self.max_gains(crowd.tick, viewpoint),
        };
        chooser.choose(crowd.grid, viewpoint, limits, max_gains, &mut self.shown);
        if chooser.gained().len() < max_gains {
            Rest::Nobody
        } else if self.is_filling(viewpoint) {
            Rest::Many
        } else {
            Rest::Some
        }
    }

    fn show_all(
        &mut self,
        crowd: Crowd<'_>,
        viewpoint: Viewpoint,
        pace: Pace,
        chooser: &mut Chooser,
    ) -> Rest {
        match pace {
            Pace::Behind => {
                chooser.keep_all(crowd.grid, viewpoint, &mut self.shown);
                Rest::Many
            }
            Pace::Normal => {
                chooser.choose_all(crowd.grid, viewpoint, &mut self.shown);
                Rest::Nobody
            }
        }
    }

    fn is_due(&self, viewer: ViewerId, crowd: Crowd<'_>, viewpoint: Viewpoint, pace: Pace) -> bool {
        let Some(last) = self.last else {
            return true;
        };
        let is_respawned = || {
            viewpoint
                .own
                .is_some_and(|own| crowd.table.body(own) == Body::Renewed)
        };
        if last.is_elsewhere(viewpoint) || is_respawned() {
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
        let is_small = crowd.viewers.saturating_mul(crowd.grid.len()) <= SMALL_WORLD;
        let turn = crowd.tick.wrapping_add(mix(viewer.0));
        is_stale && (is_small || turn.is_multiple_of(PLAN_INTERVAL))
    }

    fn max_gains(&self, tick: u64, viewpoint: Viewpoint) -> usize {
        let Some(last) = self.last else {
            return FIRST_GAINS;
        };
        let each_tick = if self.is_filling(viewpoint) {
            FILL_GAINS
        } else {
            STEADY_GAINS
        };
        let ticks = tick.wrapping_sub(last.tick).clamp(1, PLAN_INTERVAL);
        each_tick.saturating_mul(ticks as usize)
    }

    fn is_filling(&self, viewpoint: Viewpoint) -> bool {
        self.last
            .is_none_or(|last| last.rest == Rest::Many || last.is_elsewhere(viewpoint))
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
                picks.extend(row.part(Part::Update(band)));
            }
            if is_told {
                picks.extend(row.part(Part::Signals));
                picks.extend(row.part(Part::State));
            }
        });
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
