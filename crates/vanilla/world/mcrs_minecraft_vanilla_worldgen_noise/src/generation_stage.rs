use bevy_tasks::{Task, TaskPool};
use mcrs_engine_link::{InFlight, Step, TaskOutcome};
use mcrs_minecraft_anvil::{ChunkStructures, StoredSection, StructureStart};
use mcrs_minecraft_block_entity::GeneratedBlockEntity;
use mcrs_minecraft_chunk::ChunkBlocks;
use mcrs_minecraft_engine_column_lifecycle::{ColumnCoverage, LOADING_RINGS};
use mcrs_minecraft_engine_columns::{GenerationAnswer, GenerationOutcome, GenerationPin};
use mcrs_minecraft_engine_generation::stored_column;
use mcrs_minecraft_engine_section::section_states;
use mcrs_minecraft_engine_session::{ChunkTrackingView, min_column_distance};
use mcrs_minecraft_volume::ColumnLayout;
use mcrs_minecraft_worldgen_aquifer::aquifer_cells::AquiferCells;
use mcrs_minecraft_worldgen_staging::ColumnBlocks;
use mcrs_minecraft_worldgen_staging::{
    ColumnDelta, FilledSnapshot, RungMerge, Stage, StagingStore, ladder_reach,
};
use mcrs_minecraft_worldgen_staging::{PlaceBuffers, merge_column, run_region};
use mcrs_minecraft_worldgen_structure::piece::Start;
use mcrs_minecraft_worldgen_terrain::ColumnSpan;
use mcrs_minecraft_worldgen_terrain::cover_fill_group;
use mcrs_minecraft_worldgen_terrain::{ColumnFillError, FillGroup, FillWorker};
use mcrs_minecraft_worldgen_terrain::{ColumnPlan, PlanBuffers, PlanJob};
use mcrs_minecraft_worldgen_terrain::{GenerationPlanner, PlanResult, PlanTicket};
use mcrs_minecraft_worldgen_terrain::{fill_group_climate, fill_pooled};
use mcrs_voxel::ColumnPos;
use rustc_hash::{FxHashMap, FxHashSet};
use std::cmp::Reverse;
use std::collections::{BinaryHeap, VecDeque};
use std::future::Future;
use std::mem;
use std::ops::Range;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tracing::{error, info_span, trace, warn};

use crate::column_supply::{ColumnSupply, DispatchEnd, Gauges, TaskKind, Window};
use crate::generated_ticks;
use crate::generation_input::GenerationInput;
use crate::recency::Recency;
use mcrs_minecraft_worldgen_generator::stages::DimensionWorldgen;

#[derive(Ord, PartialOrd, Eq, PartialEq, Clone, Copy, Debug)]
pub(crate) struct ColumnKey {
    pub(crate) distance_sq: i32,
    pub(crate) col: ColumnPos,
}

#[derive(Ord, PartialOrd, Eq, PartialEq, Clone, Copy, Debug, Hash)]
enum Candidate {
    Column,
    Shell,
}

#[derive(Ord, PartialOrd, Eq, PartialEq, Clone, Copy, Debug)]
enum Progress {
    Pack,
    Merge(Reverse<usize>),
    Run(Reverse<usize>),
    Fill,
}

#[derive(Ord, PartialOrd, Eq, PartialEq, Clone, Copy, Debug)]
struct Ready {
    distance_sq: i32,
    progress: Progress,
    col: ColumnPos,
    candidate: Candidate,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FillTile {
    origin: ColumnPos,
    mask: u16,
}

impl FillTile {
    const SIDE: i32 = 1 << FILL_GROUP_SHIFT;

    fn of(col: ColumnPos) -> Self {
        let (x, z) = fill_group(col);
        Self {
            origin: ColumnPos::new(x << FILL_GROUP_SHIFT, z << FILL_GROUP_SHIFT),
            mask: 0,
        }
    }

    fn slots(self) -> impl Iterator<Item = (u16, ColumnPos)> {
        (0..Self::SIDE).flat_map(move |x| {
            (0..Self::SIDE).map(move |z| {
                let bit = 1 << (x * Self::SIDE + z);
                (bit, ColumnPos::new(self.origin.x + x, self.origin.z + z))
            })
        })
    }

    pub(crate) fn columns(self) -> impl Iterator<Item = ColumnPos> {
        self.slots()
            .filter(move |(bit, _)| self.mask & bit != 0)
            .map(|(_, col)| col)
    }
}

pub(crate) enum InFlightStage {
    Column(ColumnPos),
    Fill(FillTile),
    Pack(ColumnPos),
    Plan(PlanTicket),
}

pub(crate) enum StageResult {
    Planned(PlanResult),
    Filled(Vec<FilledSnapshot>),
    Ran(usize, Vec<(ColumnPos, ColumnDelta)>),
    Merged(usize, Box<FilledSnapshot>),
    Packed(GenerationAnswer),
}

impl StageResult {
    fn kind(&self) -> TaskKind {
        match self {
            StageResult::Planned(..) => TaskKind::Plan,
            StageResult::Filled(..) => TaskKind::Fill,
            StageResult::Ran(..) => TaskKind::Run,
            StageResult::Merged(..) => TaskKind::Merge,
            StageResult::Packed(..) => TaskKind::Pack,
        }
    }
}

pub(crate) struct StageOutput {
    pub(crate) result: StageResult,
    pub(crate) column: Option<ColumnBlocks>,
    pub(crate) fill_worker: Option<FillWorker>,
    pub(crate) plan_buffers: Option<PlanBuffers>,
    pub(crate) place_buffers: Option<PlaceBuffers>,
    pub(crate) work: Duration,
}

impl StageOutput {
    fn of(result: StageResult) -> Self {
        Self {
            result,
            column: None,
            fill_worker: None,
            plan_buffers: None,
            place_buffers: None,
            work: Duration::ZERO,
        }
    }
}

pub(crate) const GENERATION_ATTEMPTS: u8 = 3;

pub(crate) const RELEASABLE_COLUMNS: usize = 4096;

const KEPT_PER_STEP: usize = 64;

struct PackInputs {
    col: ColumnPos,
    merged: Arc<FilledSnapshot>,
    starts: Option<Vec<(ColumnPos, Start)>>,
    block_entities: Vec<GeneratedBlockEntity>,
}

pub(crate) struct GenerationStage {
    pub(crate) ctx: Option<Arc<DimensionWorldgen>>,
    rows: Range<i32>,
    pub(crate) priority_index: FxHashMap<ColumnPos, ColumnKey>,
    pinned: FxHashSet<ColumnPos>,
    pub(crate) in_flight: InFlight<InFlightStage, Task<()>>,
    ready: BinaryHeap<Reverse<Ready>>,
    plan_jobs: VecDeque<PlanJob>,
    jobs: Vec<PlanJob>,
    unscreened: Vec<ColumnPos>,
    views: Vec<ChunkTrackingView>,
    centres: Vec<ColumnPos>,
    pub(crate) abandoned: Vec<ColumnPos>,
    pub(crate) attempts: FxHashMap<ColumnPos, u8>,
    pub(crate) failed: Vec<ColumnPos>,
    answers: Vec<GenerationAnswer>,
    packing: FxHashSet<ColumnPos>,
    covered: FxHashMap<ColumnPos, u32>,
    cover_pins: FxHashSet<ColumnPos>,
    pins: FxHashMap<ColumnPos, u32>,
    pin_reach: i32,
    releasable: Recency,
    releasable_bound: usize,
    forgotten: Recency,
    pub(crate) store: StagingStore,
    pub(crate) column_pool: Vec<ColumnBlocks>,
    pub(crate) fill_pool: Vec<FillWorker>,
    pub(crate) plan_pool: Vec<PlanBuffers>,
    pub(crate) place_pool: Vec<PlaceBuffers>,
    pub(crate) planner: GenerationPlanner,
    pub(crate) parked: Vec<ColumnPos>,
    woken: Vec<ColumnPos>,
    pub(crate) prefetch: Vec<ColumnKey>,
    pub(crate) pool: &'static TaskPool,
    supply: ColumnSupply,
}

impl GenerationStage {
    pub(crate) fn new(pool: &'static TaskPool, rows: Range<i32>) -> Self {
        Self {
            ctx: None,
            rows,
            priority_index: FxHashMap::default(),
            pinned: FxHashSet::default(),
            in_flight: InFlight::default(),
            ready: BinaryHeap::new(),
            plan_jobs: VecDeque::new(),
            jobs: Vec::new(),
            unscreened: Vec::new(),
            views: Vec::new(),
            centres: Vec::new(),
            abandoned: Vec::new(),
            attempts: FxHashMap::default(),
            failed: Vec::new(),
            answers: Vec::new(),
            packing: FxHashSet::default(),
            covered: FxHashMap::default(),
            cover_pins: FxHashSet::default(),
            pins: FxHashMap::default(),
            pin_reach: ladder_reach(1),
            releasable: Recency::default(),
            releasable_bound: RELEASABLE_COLUMNS,
            forgotten: Recency::default(),
            store: StagingStore::default(),
            column_pool: Vec::new(),
            fill_pool: Vec::new(),
            plan_pool: Vec::new(),
            place_pool: Vec::new(),
            planner: GenerationPlanner::default(),
            parked: Vec::new(),
            woken: Vec::new(),
            prefetch: Vec::new(),
            pool,
            supply: ColumnSupply::default(),
        }
    }

    pub(crate) fn bound_releasable(&mut self, columns: usize) {
        self.releasable_bound = columns;
    }

    pub(crate) fn report_as(&mut self, dimension: String) {
        self.supply.name(dimension);
    }

    pub(crate) fn workers(&self) -> usize {
        self.pool.thread_num().max(1)
    }

    pub(crate) fn look_ahead(&self) -> usize {
        self.workers()
    }

    pub(crate) fn task_bound(&self) -> usize {
        self.workers().saturating_add(self.look_ahead())
    }

    pub(crate) fn queued(&self) -> usize {
        self.in_flight.len().saturating_sub(self.workers())
    }

    fn has_room(&self) -> bool {
        self.in_flight.len() < self.task_bound()
    }

    pub(crate) fn rungs(&self) -> usize {
        self.ctx
            .as_ref()
            .map_or(1, |ctx| ctx.decoration.rung_count())
    }

    pub(crate) fn fill_reach(&self) -> i32 {
        ladder_reach(self.rungs())
    }

    pub(crate) fn feeds_a_wanted_column(&self, col: ColumnPos) -> bool {
        let rungs = self.rungs();
        self.wanted_within(col, ladder_reach(rungs), top_of_ladder(rungs))
    }

    pub(crate) fn wanted_within(&self, col: ColumnPos, radius: i32, done: Stage) -> bool {
        col.square(radius).any(|u| {
            self.priority_index.contains_key(&u) && self.store.stage(u).is_none_or(|at| at < done)
        })
    }

    pub(crate) fn park(&mut self, col: ColumnPos) {
        if !self.parked.contains(&col) {
            self.parked.push(col);
        }
    }

    fn key(&self, col: ColumnPos) -> ColumnKey {
        ColumnKey {
            distance_sq: min_column_distance(&col, &self.centres),
            col,
        }
    }

    fn enqueue(&mut self, col: ColumnPos) {
        if let Some(owed) = owed(&self.store, col, self.rungs()) {
            self.ready.push(Reverse(Ready {
                distance_sq: self.key(col).distance_sq,
                progress: owed.progress(),
                col,
                candidate: Candidate::Column,
            }));
        }
    }

    fn enqueue_around(&mut self, col: ColumnPos) {
        for near in col.square(1) {
            self.enqueue(near);
        }
    }

    #[cfg(test)]
    pub(crate) fn is_in_flight(&self, col: ColumnPos) -> bool {
        matches!(
            self.store.stage(col),
            Some(Stage::Planning | Stage::Filling | Stage::Running(_) | Stage::Merging(_))
        )
    }

    #[cfg(test)]
    pub(crate) fn evict(&mut self, col: ColumnPos) {
        self.restart(col);
    }

    #[cfg(test)]
    pub(crate) fn stranded(&self) -> Option<ColumnPos> {
        let rungs = self.rungs();
        let queued: FxHashSet<(ColumnPos, Candidate)> = self
            .ready
            .iter()
            .map(|Reverse(ready)| (ready.col, ready.candidate))
            .collect();
        let dispatched =
            |v: ColumnPos| queued.contains(&(v, Candidate::Column)) || self.parked.contains(&v);
        self.priority_index
            .keys()
            .filter(|&&wanted| {
                !self.packing.contains(&wanted) && !queued.contains(&(wanted, Candidate::Shell))
            })
            .find_map(|&wanted| {
                let climbs = self
                    .store
                    .stage(wanted)
                    .is_none_or(|at| at < top_of_ladder(rungs));
                let reach = if climbs { self.fill_reach() } else { 0 };
                wanted.square(reach).find(|&v| {
                    let waits = match self.store.stage(v) {
                        Some(Stage::Planning) => true,
                        _ => owed(&self.store, v, rungs)
                            .is_some_and(|owed| v.chebyshev_distance(wanted) <= owed.reach(rungs)),
                    };
                    waits && !dispatched(v)
                })
            })
    }

    fn forget(&mut self, col: ColumnPos) {
        if self
            .store
            .stage(col)
            .is_some_and(|stage| stage > Stage::Filling)
        {
            self.forgotten.insert(col);
            while self.forgotten.len() > self.releasable_bound {
                self.forgotten.pop_oldest();
            }
        }
        self.store.forget(col);
        self.releasable.remove(col);
    }

    fn enqueue_shell(&mut self, key: ColumnKey) {
        self.ready.push(Reverse(Ready {
            distance_sq: key.distance_sq,
            progress: Progress::Fill,
            col: key.col,
            candidate: Candidate::Shell,
        }));
    }

    fn restart(&mut self, col: ColumnPos) {
        self.forget(col);
        self.enqueue(col);
        if let Some(&key) = self.priority_index.get(&col) {
            self.enqueue_shell(key);
        }
    }

    fn pinning(&self, col: ColumnPos) -> bool {
        self.priority_index.contains_key(&col)
            || self.packing.contains(&col)
            || self.cover_pins.contains(&col)
    }

    fn repin(&mut self, col: ColumnPos, was: bool) {
        let now = self.pinning(col);
        if was == now {
            return;
        }
        for near in col.square(self.pin_reach) {
            if now {
                let count = self.pins.entry(near).or_default();
                *count = count.saturating_add(1);
                self.releasable.remove(near);
                continue;
            }
            let Some(count) = self.pins.get_mut(&near) else {
                continue;
            };
            *count = count.saturating_sub(1);
            if *count == 0 {
                self.pins.remove(&near);
                self.release(near);
            }
        }
    }

    fn release(&mut self, col: ColumnPos) {
        if self.store.stage(col).is_some() {
            self.releasable.insert(col);
        }
    }

    fn rebuild_pins(&mut self) {
        self.pin_reach = self.fill_reach();
        self.pins.clear();
        self.releasable.clear();
        let pinning: FxHashSet<ColumnPos> = self
            .priority_index
            .keys()
            .chain(self.packing.iter())
            .chain(self.cover_pins.iter())
            .copied()
            .collect();
        for col in pinning {
            for near in col.square(self.pin_reach) {
                let count = self.pins.entry(near).or_default();
                *count = count.saturating_add(1);
            }
        }
        let unpinned: Vec<ColumnPos> = self
            .store
            .stages()
            .map(|(col, _)| col)
            .filter(|col| !self.pins.contains_key(col))
            .collect();
        for col in unpinned {
            self.release(col);
        }
    }

    fn is_at_rest(&self) -> bool {
        (self.views.is_empty() || self.covered.is_empty())
            && self.cover_pins.is_empty()
            && self.ready.is_empty()
            && mcrs_engine_link::Stage::is_idle(self)
    }

    fn evict_releasable(&mut self) {
        let bound = if self.is_at_rest() {
            0
        } else {
            self.releasable_bound
        };
        let near_view = self.fill_reach().saturating_add(LOADING_RINGS);
        let mut kept = 0;
        while self.releasable.len() > bound && kept < KEPT_PER_STEP {
            let Some(col) = self.releasable.pop_oldest() else {
                break;
            };
            if self.within_views(col, near_view) {
                self.releasable.insert(col);
                kept += 1;
                continue;
            }
            self.forget(col);
            self.supply.evicted();
        }
    }

    fn cover(&mut self, coverage: Vec<ColumnCoverage>) {
        for change in coverage {
            match change {
                ColumnCoverage::Entered(column) => {
                    let was = self.pinning(column);
                    let count = self.covered.entry(column).or_default();
                    *count = count.saturating_add(1);
                    if *count == 1 && self.store.stage(column) != Some(Stage::Delivered) {
                        self.cover_pins.insert(column);
                    }
                    self.repin(column, was);
                }
                ColumnCoverage::Left(column) => {
                    let was = self.pinning(column);
                    if let Some(count) = self.covered.get_mut(&column) {
                        *count = count.saturating_sub(1);
                        if *count == 0 {
                            self.covered.remove(&column);
                            self.cover_pins.remove(&column);
                        }
                    }
                    self.repin(column, was);
                }
                ColumnCoverage::Unlit(_) => {}
            }
        }
    }

    fn bury_around(&mut self, col: ColumnPos) {
        for near in col.square(1) {
            if self.store.stage(near) == Some(Stage::Delivered)
                && self.store.neighbourhood_reached(near, Stage::Delivered)
            {
                self.store.tombstone(near);
            }
        }
    }

    fn reopen_around(&mut self, col: ColumnPos) {
        for near in col.square(1) {
            if self.store.stage(near) == Some(Stage::Delivered) && self.store.merged(near).is_none()
            {
                self.restart(near);
            }
        }
    }

    pub(crate) fn want(&mut self, col: ColumnPos, pin: GenerationPin) {
        if pin == GenerationPin::Ticket {
            self.pinned.insert(col);
        }
        if self.priority_index.contains_key(&col) {
            return;
        }
        let key = self.key(col);
        let was = self.pinning(col);
        self.priority_index.insert(col, key);
        self.repin(col, was);
        self.enqueue_shell(key);
        self.prefetch.push(key);
        self.unscreened.push(col);
    }

    pub(crate) fn screen(&mut self, views: Vec<ChunkTrackingView>) {
        let views_moved = views != self.views;
        self.views = views;
        let unscreened = mem::take(&mut self.unscreened);
        if !self.views.is_empty() {
            let stale: Vec<ColumnKey> = if views_moved {
                self.priority_index.values().copied().collect()
            } else {
                unscreened
                    .iter()
                    .filter_map(|col| self.priority_index.get(col).copied())
                    .collect()
            };
            for key in stale {
                if !self.pinned.contains(&key.col) && !self.within_views(key.col, LOADING_RINGS) {
                    self.abandon(key);
                }
            }
        }
    }

    pub(crate) fn centre(&mut self, centres: Vec<ColumnPos>) {
        self.centres = centres;
        if !self.centres.is_empty() {
            self.reprioritize();
        }
    }

    fn within_views(&self, col: ColumnPos, slack: i32) -> bool {
        self.views.iter().any(|view| view.reaches(col, slack))
    }

    fn abandon(&mut self, key: ColumnKey) {
        trace!("Canceling stale column {:?}", key);
        let col = key.col;
        if self.packing.contains(&col) {
            return;
        }
        if self.unwant(col).is_some() {
            self.abandoned.push(col);
        }
    }

    fn unwant(&mut self, col: ColumnPos) -> Option<ColumnKey> {
        let was = self.pinning(col);
        self.pinned.remove(&col);
        self.cover_pins.remove(&col);
        let key = self.priority_index.remove(&col);
        self.repin(col, was);
        key
    }

    fn settle_answer(&mut self, col: ColumnPos) {
        let was = self.pinning(col);
        self.packing.remove(&col);
        self.pinned.remove(&col);
        self.cover_pins.remove(&col);
        self.priority_index.remove(&col);
        self.repin(col, was);
    }

    fn reprioritize(&mut self) {
        let centres = &self.centres;
        let updates: Vec<KeyChange> = self
            .priority_index
            .iter()
            .filter_map(|(&col, &old)| {
                let distance_sq = min_column_distance(&col, centres);
                (distance_sq != old.distance_sq).then_some(KeyChange {
                    new: ColumnKey { distance_sq, col },
                })
            })
            .collect();
        for KeyChange { new } in updates {
            self.priority_index.insert(new.col, new);
        }
        let mut entries = mem::take(&mut self.ready).into_vec();
        for Reverse(entry) in &mut entries {
            entry.distance_sq = min_column_distance(&entry.col, centres);
        }
        self.ready = BinaryHeap::from(entries);
    }

    pub(crate) fn finish_stage(&mut self, mut outcome: TaskOutcome<StageOutput>) {
        if let TaskOutcome::Finished { output, .. } = &mut outcome {
            self.supply.worked(output.result.kind(), output.work);
            let max = self.task_bound();
            if let Some(column) = output.column.take()
                && self.column_pool.len() < max
            {
                self.column_pool.push(column);
            }
            if let Some(worker) = output.fill_worker.take()
                && self.fill_pool.len() < max
            {
                self.fill_pool.push(worker);
            }
            if let Some(worker) = output.plan_buffers.take()
                && self.plan_pool.len() < max
            {
                self.plan_pool.push(worker);
            }
            if let Some(buffers) = output.place_buffers.take()
                && self.place_pool.len() < max
            {
                self.place_pool.push(buffers);
            }
        }
        let Some(payload) = self.in_flight.retire(outcome.id()) else {
            return;
        };
        let result = match outcome {
            TaskOutcome::Finished { output, .. } => Some(output.result),
            TaskOutcome::Dropped { .. } => None,
        };
        match (payload, result) {
            (InFlightStage::Plan(_), Some(StageResult::Planned(planned))) => {
                self.planner.accept(planned);
                self.wake_parked();
            }
            (InFlightStage::Plan(ticket), _) => {
                self.planner.abandon(ticket);
                self.wake_parked();
            }
            (InFlightStage::Pack(_), Some(StageResult::Packed(answer))) => {
                self.answers.push(answer);
            }
            (InFlightStage::Pack(col), _) => {
                self.settle_answer(col);
                error!(?col, "the pack of a column ended without a result");
                self.failed.push(col);
            }
            (InFlightStage::Fill(group), result) => {
                if let Some(StageResult::Filled(snapshots)) = result {
                    for snapshot in snapshots {
                        self.settle_fill(snapshot);
                    }
                }
                for col in group.columns() {
                    if self.store.stage(col) == Some(Stage::Filling) {
                        error!(?col, "the fill of a column ended without a result");
                        self.fail(col);
                    }
                }
            }
            (InFlightStage::Column(col), Some(StageResult::Ran(rung, deltas))) => {
                if self.admits(col, Stage::Running(rung as u8)) {
                    for (target, delta) in deltas {
                        self.store.push_delta(col, rung, target, delta);
                    }
                    self.store.set_stage(col, Stage::Ran(rung as u8));
                    self.climbed(col);
                }
            }
            (InFlightStage::Column(col), Some(StageResult::Merged(rung, merged))) => {
                if self.admits(col, Stage::Merging(rung as u8)) {
                    self.store.commit_merge(col, rung, Arc::new(*merged));
                    self.climbed(col);
                }
            }
            (InFlightStage::Column(col), _) => {
                error!(?col, "the generation of a column ended without a result");
                self.fail(col);
            }
        }
    }

    fn admits(&self, col: ColumnPos, ticket: Stage) -> bool {
        self.store.stage(col) == Some(ticket)
    }

    fn settle_fill(&mut self, snapshot: FilledSnapshot) {
        let col = snapshot.col;
        if !self.admits(col, Stage::Filling) {
            return;
        }
        self.store.insert_filled(snapshot);
        self.store.set_stage(col, Stage::Filled);
        self.climbed(col);
    }

    fn climbed(&mut self, col: ColumnPos) {
        self.enqueue_around(col);
    }

    pub(crate) fn fail(&mut self, col: ColumnPos) {
        self.forget(col);
        if !self.feeds_a_wanted_column(col) {
            self.attempts.remove(&col);
            return;
        }
        let attempts = self.attempts.entry(col).or_default();
        *attempts = attempts.saturating_add(1);
        if *attempts < GENERATION_ATTEMPTS {
            self.restart(col);
            return;
        }
        self.attempts.remove(&col);
        let done = top_of_ladder(self.rungs());
        for wanted in col.square(self.fill_reach()) {
            if self.store.stage(wanted).is_some_and(|at| at >= done) {
                continue;
            }
            if self.unwant(wanted).is_some() {
                self.failed.push(wanted);
            }
        }
    }

    pub(crate) fn release_attempts(&mut self) {
        if self.attempts.is_empty() {
            return;
        }
        let mut attempts = mem::take(&mut self.attempts);
        attempts.retain(|&col, _| self.feeds_a_wanted_column(col));
        self.attempts = attempts;
    }

    pub(crate) fn wake_parked(&mut self) {
        let Self {
            ctx,
            store,
            planner,
            parked,
            woken,
            releasable,
            ..
        } = self;
        let inputs = ctx
            .as_ref()
            .map(|ctx| ctx.terrain.plan_inputs(&ctx.structures));
        parked.retain(|&col| {
            let stage = store.stage(col);
            let waits = inputs.as_ref().is_some_and(|inputs| match stage {
                Some(Stage::Planning) => planner.fill_waits(inputs, fill_group_span(col)),
                _ => planner.starts_wait(inputs, col),
            });
            if waits {
                return true;
            }
            if stage == Some(Stage::Planning) {
                store.forget(col);
                releasable.remove(col);
            }
            woken.push(col);
            false
        });
        let mut woken = mem::take(&mut self.woken);
        for col in woken.drain(..) {
            self.enqueue(col);
        }
        self.woken = woken;
    }

    pub(crate) fn retain_plans(&mut self) {
        if !self.planner.wants_retain() {
            return;
        }
        let reach = self.fill_reach();
        if let Some(inputs) = self
            .ctx
            .as_ref()
            .map(|ctx| ctx.terrain.plan_inputs(&ctx.structures))
        {
            let undelivered = self
                .store
                .stages()
                .filter(|&(_, stage)| stage != Stage::Delivered)
                .map(|(col, _)| col);
            let held = self.priority_index.keys().copied().chain(undelivered);
            self.planner.retain(&inputs, held, reach);
        }
        self.wake_parked();
    }

    fn awaits_starts(&self, col: ColumnPos) -> bool {
        self.ctx
            .as_ref()
            .map(|ctx| ctx.terrain.plan_inputs(&ctx.structures))
            .is_some_and(|inputs| self.planner.starts_wait(&inputs, col))
    }

    fn dispatch_pack(
        &mut self,
        step: &mut Step<'_, Self>,
        ctx: &Arc<DimensionWorldgen>,
        col: ColumnPos,
    ) {
        if self.packing.contains(&col) {
            return;
        }
        if self.awaits_starts(col) {
            self.park(col);
            return;
        }
        let Some(merged) = self.store.merged(col).cloned() else {
            self.restart(col);
            return;
        };
        let inputs = ctx.terrain.plan_inputs(&ctx.structures);
        let starts = self.planner.reaching(&inputs, col);
        if starts.is_none() {
            error!(
                column = ?col,
                "the structure starts of a delivered column were not planned"
            );
        }
        let block_entities = self.store.deliver(col);
        self.bury_around(col);
        let inputs = PackInputs {
            col,
            merged,
            starts,
            block_entities,
        };
        let ctx = Arc::clone(ctx);
        let rows = self.rows.clone();
        let was = self.pinning(col);
        self.packing.insert(col);
        self.repin(col, was);
        self.supply.spawned(TaskKind::Pack);
        self.spawn(step, InFlightStage::Pack(col), async move {
            StageOutput::of(StageResult::Packed(pack(&ctx, rows, inputs)))
        });
    }
}

fn pack(ctx: &DimensionWorldgen, rows: Range<i32>, inputs: PackInputs) -> GenerationAnswer {
    let PackInputs {
        col,
        merged,
        starts,
        block_entities,
    } = inputs;
    let states = ctx.terrain.blocks.state_count();
    let bottom = merged.layout.min_section_y();
    let sections: Option<Vec<StoredSection>> = rows
        .clone()
        .map(|y| {
            let (blocks, biomes) = y
                .checked_sub(bottom)
                .and_then(|slot| usize::try_from(slot).ok())
                .and_then(|slot| merged.sections.get(slot))
                .and_then(Option::as_ref)?;
            Some(StoredSection::new(
                ChunkBlocks::new(section_states(blocks, states)),
                biomes.clone(),
                None,
                None,
            ))
        })
        .collect();
    let heightmaps = merged.maps.clone();
    let ticks = generated_ticks::column_ticks(&merged.ticks, &ctx.terrain.blocks);
    let structures = structures_for(ctx, starts, col);
    let stored = if let Some(sections) = sections {
        Some(stored_column(
            rows.start,
            sections,
            heightmaps,
            block_entities,
            structures,
            ticks,
        ))
    } else {
        warn!(
            x = col.x,
            z = col.z,
            "a generated column lacks the blocks of a section"
        );
        None
    };
    GenerationAnswer {
        column: col,
        outcome: stored.map_or(GenerationOutcome::Failed, |stored| {
            GenerationOutcome::Generated(Box::new(stored))
        }),
    }
}

fn structures_for(
    ctx: &DimensionWorldgen,
    starts: Option<Vec<(ColumnPos, Start)>>,
    column: ColumnPos,
) -> ChunkStructures {
    let index = &*ctx.structures;
    let Some(starts) = starts else {
        return ChunkStructures::default();
    };
    let mut structures = ChunkStructures::default();
    for (start_column, start) in starts {
        let Some(structure) = index.structure(start.structure) else {
            continue;
        };
        let id = structure.id.clone();
        structures
            .references
            .entry(id.clone())
            .or_default()
            .insert(start_column);
        if start_column != column {
            continue;
        }
        let context = index.piece_context(start.structure);
        let pieces = start
            .pieces
            .iter()
            .filter_map(|piece| match context.saved::<mcrs_minecraft_nbt::Error>(piece) {
                Ok(saved) => Some(saved),
                Err(error) => {
                    error!(structure = %id, %error, "a generated piece does not convert to NBT");
                    None
                }
            })
            .collect::<Vec<_>>();
        if !pieces.is_empty() {
            structures.starts.insert(
                id,
                StructureStart {
                    references: 0,
                    pieces,
                },
            );
        }
    }
    structures
}

struct KeyChange {
    new: ColumnKey,
}

pub(crate) const FILL_GROUP_SHIFT: u32 = 2;

pub(crate) fn fill_group(col: ColumnPos) -> (i32, i32) {
    (col.x >> FILL_GROUP_SHIFT, col.z >> FILL_GROUP_SHIFT)
}

pub(crate) fn fill_group_span(col: ColumnPos) -> ColumnSpan {
    let (x, z) = fill_group(col);
    let side = 1 << FILL_GROUP_SHIFT;
    ColumnSpan {
        min_x: x << FILL_GROUP_SHIFT,
        min_z: z << FILL_GROUP_SHIFT,
        max_x: (x << FILL_GROUP_SHIFT) + side - 1,
        max_z: (z << FILL_GROUP_SHIFT) + side - 1,
    }
}

pub(crate) fn top_of_ladder(rungs: usize) -> Stage {
    match rungs.checked_sub(1) {
        Some(last) => Stage::Merged(last as u8),
        None => Stage::Filled,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Owed {
    Fill,
    Run(usize),
    Merge(usize),
    Pack,
}

impl Owed {
    fn reach(self, rungs: usize) -> i32 {
        let rung_reach = |rung: usize| ladder_reach(rungs.saturating_sub(rung.saturating_add(1)));
        match self {
            Owed::Fill => ladder_reach(rungs),
            Owed::Run(rung) => rung_reach(rung).saturating_add(1),
            Owed::Merge(rung) => rung_reach(rung),
            Owed::Pack => 0,
        }
    }

    fn progress(self) -> Progress {
        match self {
            Owed::Fill => Progress::Fill,
            Owed::Run(rung) => Progress::Run(Reverse(rung)),
            Owed::Merge(rung) => Progress::Merge(Reverse(rung)),
            Owed::Pack => Progress::Pack,
        }
    }
}

fn owed(store: &StagingStore, v: ColumnPos, rungs: usize) -> Option<Owed> {
    let Some(stage) = store.stage(v) else {
        return Some(Owed::Fill);
    };
    if stage >= top_of_ladder(rungs) {
        return Some(Owed::Pack);
    }
    let owed = match stage {
        Stage::Filled if rungs > 0 => Owed::Run(0),
        Stage::Merged(rung) if usize::from(rung) + 1 < rungs => Owed::Run(usize::from(rung) + 1),
        Stage::Ran(rung) => Owed::Merge(usize::from(rung)),
        _ => return None,
    };
    store.neighbourhood_reached(v, stage).then_some(owed)
}

impl mcrs_engine_link::Stage for GenerationStage {
    const NAME: &'static str = "ColumnGen";

    type Input = GenerationInput;
    type Output = GenerationAnswer;
    type TaskOutput = StageOutput;

    fn receive(&mut self, input: GenerationInput) {
        let started = Instant::now();
        self.receive_input(input);
        let ended = Instant::now();
        self.supply
            .received(ended.saturating_duration_since(started));
        self.supply.busy(started, ended);
    }

    fn finish(&mut self, outcome: TaskOutcome<StageOutput>) {
        let started = Instant::now();
        self.finish_stage(outcome);
        let ended = Instant::now();
        self.supply
            .finished(ended.saturating_duration_since(started));
        self.supply.busy(started, ended);
    }

    fn step(&mut self, step: &mut Step<'_, Self>) {
        let started = Instant::now();
        self.step_once(step);
        let ended = Instant::now();
        self.supply.busy(started, ended);
        let window = if self.is_idle() {
            Window::Idle
        } else {
            Window::Open
        };
        let Self {
            supply,
            in_flight,
            ready,
            plan_jobs,
            parked,
            store,
            pool,
            ..
        } = self;
        let workers = pool.thread_num().max(1);
        supply.close(ended, window, || Gauges {
            workers,
            in_flight: in_flight.len(),
            queued: in_flight.len().saturating_sub(workers),
            ready: ready.len(),
            plan_jobs: plan_jobs.len(),
            parked: parked.len(),
            staged: store.len(),
            staged_bytes: store.bytes_held(),
        });
    }

    fn has_work(&self) -> bool {
        let dispatchable = self.ctx.is_some()
            && self.has_room()
            && !(self.ready.is_empty() && self.plan_jobs.is_empty());
        dispatchable
            || !self.abandoned.is_empty()
            || !self.failed.is_empty()
            || !self.answers.is_empty()
    }

    fn is_idle(&self) -> bool {
        self.priority_index.is_empty()
            && self.in_flight.is_empty()
            && self.abandoned.is_empty()
            && self.failed.is_empty()
            && self.answers.is_empty()
    }
}

impl GenerationStage {
    fn receive_input(&mut self, input: GenerationInput) {
        match input {
            GenerationInput::Context(ctx) => {
                self.ctx = Some(Arc::new(*ctx));
                if self.fill_reach() != self.pin_reach {
                    self.rebuild_pins();
                }
                self.planner.reset();
                self.wake_parked();
            }
            GenerationInput::Want { column, pin } => self.want(column, pin),
            GenerationInput::Views { views, coverage } => {
                self.cover(coverage);
                self.screen(views);
            }
            GenerationInput::Centres(centres) => self.centre(centres),
        }
    }

    fn step_once(&mut self, step: &mut Step<'_, Self>) {
        for column in self.abandoned.drain(..) {
            step.emit(GenerationAnswer {
                column,
                outcome: GenerationOutcome::Abandoned,
            });
        }
        for column in self.failed.drain(..) {
            step.emit(GenerationAnswer {
                column,
                outcome: GenerationOutcome::Failed,
            });
        }
        if !self.answers.is_empty() {
            let _span = info_span!("world::column_emit").entered();
            let mut answers = mem::take(&mut self.answers);
            for answer in answers.drain(..) {
                self.settle_answer(answer.column);
                step.emit(answer);
            }
            self.answers = answers;
        }
        self.dispatch(step);
        self.evict_releasable();
        self.retain_plans();
        self.release_attempts();
    }

    fn dispatch(&mut self, step: &mut Step<'_, Self>) {
        let Some(ctx) = self.ctx.clone() else {
            return;
        };
        let _span = info_span!("world::column_dispatch").entered();
        let started = Instant::now();
        self.prefetch_plans(&ctx);
        let before = self.in_flight.len();
        while self.has_room() {
            if let Some(job) = self.plan_jobs.pop_front() {
                self.spawn_plan(step, &ctx, job);
                continue;
            }
            let Some(Reverse(ready)) = self.ready.pop() else {
                break;
            };
            self.dispatch_ready(step, &ctx, ready);
            self.plan_jobs.extend(self.jobs.drain(..));
        }
        let end = DispatchEnd {
            ready: self.ready.len(),
            queued: self.queued(),
        };
        self.supply.dispatched(started, Instant::now(), &end);
        if self.in_flight.len() > before {
            trace!(
                in_flight = self.in_flight.len(),
                staged = self.store.len(),
                ready = self.ready.len(),
                "dispatched column stages"
            );
        }
    }

    fn prefetch_plans(&mut self, ctx: &DimensionWorldgen) {
        let inputs = ctx.terrain.plan_inputs(&ctx.structures);
        let reach = self.fill_reach();
        self.prefetch.sort_unstable();
        for key in self.prefetch.drain(..) {
            self.planner
                .prefetch(&inputs, ColumnSpan::around(key.col, reach), &mut self.jobs);
        }
        self.plan_jobs.extend(self.jobs.drain(..));
    }

    fn dispatch_ready(
        &mut self,
        step: &mut Step<'_, Self>,
        ctx: &Arc<DimensionWorldgen>,
        ready: Ready,
    ) {
        let rungs = ctx.decoration.rung_count();
        let col = ready.col;
        match ready.candidate {
            Candidate::Shell => {
                if !self.priority_index.contains_key(&col) {
                    return;
                }
                for v in col.square(Owed::Fill.reach(rungs)) {
                    if owed(&self.store, v, rungs)
                        .is_some_and(|owed| v.chebyshev_distance(col) <= owed.reach(rungs))
                    {
                        self.enqueue(v);
                    }
                }
            }
            Candidate::Column => match owed(&self.store, col, rungs) {
                Some(Owed::Pack) => {
                    if self.priority_index.contains_key(&col)
                        || self.store.stage(col) != Some(Stage::Delivered)
                    {
                        self.dispatch_pack(step, ctx, col);
                    }
                }
                Some(owed) if self.wanted_within(col, owed.reach(rungs), top_of_ladder(rungs)) => {
                    self.dispatch_owed(step, ctx, col, owed);
                }
                _ => {}
            },
        }
    }

    fn spawn<F>(&mut self, step: &mut Step<'_, Self>, payload: InFlightStage, work: F)
    where
        F: Future<Output = StageOutput> + Send + 'static,
    {
        let end = step.begin_task();
        let id = end.id();
        let task = self.pool.spawn(async move {
            let started = Instant::now();
            let mut output = work.await;
            output.work = started.elapsed();
            end.finish(output);
        });
        self.in_flight.push(id, payload, task);
    }

    fn spawn_plan(
        &mut self,
        step: &mut Step<'_, Self>,
        ctx: &Arc<DimensionWorldgen>,
        job: PlanJob,
    ) {
        let end = step.begin_task();
        let id = end.id();
        let ticket = job.ticket();
        let ctx = Arc::clone(ctx);
        let mut worker = self.plan_pool.pop().unwrap_or_default();
        let task = self.pool.spawn(async move {
            let started = Instant::now();
            let inputs = ctx.terrain.plan_inputs(&ctx.structures);
            let planned = job.run(&inputs, &mut worker);
            end.finish(StageOutput {
                plan_buffers: Some(worker),
                work: started.elapsed(),
                ..StageOutput::of(StageResult::Planned(planned))
            });
        });
        self.supply.spawned(TaskKind::Plan);
        self.in_flight.push(id, InFlightStage::Plan(ticket), task);
    }

    fn plan_fill(&mut self, ctx: &DimensionWorldgen, col: ColumnPos) -> Option<ColumnPlan> {
        let inputs = ctx.terrain.plan_inputs(&ctx.structures);
        self.planner
            .fill(&inputs, col, fill_group_span(col), &mut self.jobs)
    }

    fn dispatch_fill(
        &mut self,
        step: &mut Step<'_, Self>,
        ctx: &Arc<DimensionWorldgen>,
        first: ColumnPos,
    ) {
        let rungs = ctx.decoration.rung_count();
        let done = top_of_ladder(rungs);
        let mut group = FillTile::of(first);
        let mut fills = Vec::new();
        for (bit, col) in group.slots() {
            if owed(&self.store, col, rungs) != Some(Owed::Fill)
                || !self.wanted_within(col, Owed::Fill.reach(rungs), done)
            {
                continue;
            }
            if let Some(plan) = self.plan_fill(ctx, col) {
                if self.forgotten.remove(col) {
                    self.supply.refilled();
                }
                self.reopen_around(col);
                self.store.set_stage(col, Stage::Filling);
                group.mask |= bit;
                fills.push((col, plan));
            } else {
                self.store.set_stage(col, Stage::Planning);
                self.park(col);
            }
        }
        if fills.is_empty() {
            return;
        }
        let mut worker = self.warmest_fill_worker(group);
        let ctx = Arc::clone(ctx);
        let mut column = self.pooled_column(ctx.terrain.layout);
        self.supply.spawned_fill(fills.len());
        self.spawn(step, InFlightStage::Fill(group), async move {
            let columns = || fills.iter().map(|(col, _)| *col);
            let mut fill_group = FillGroup::default();
            let covered = fill_group_climate(&ctx.terrain, columns(), &mut worker.buffers.climate)
                .and_then(|climate| {
                    fill_group.climate = climate;
                    fill_group.cells = AquiferCells::default();
                    cover_fill_group(&ctx.terrain.terrain, columns(), &mut fill_group.cells)
                        .map_err(ColumnFillError::from)
                });
            let snapshots = match covered {
                Ok(()) => fills
                    .into_iter()
                    .filter_map(|(col, plan)| {
                        fill_pooled(
                            &ctx.terrain,
                            &ctx.structures,
                            col,
                            plan,
                            &mut fill_group,
                            &mut column,
                            &mut worker,
                        )
                        .inspect_err(|err| {
                            error!(x = col.x, z = col.z, %err, "a column cannot be filled");
                        })
                        .ok()
                    })
                    .collect(),
                Err(err) => {
                    error!(origin = ?group.origin, %err, "a fill group has no climate");
                    Vec::new()
                }
            };
            StageOutput {
                column: Some(column),
                fill_worker: Some(worker),
                ..StageOutput::of(StageResult::Filled(snapshots))
            }
        });
    }

    fn pooled_column(&mut self, layout: ColumnLayout) -> ColumnBlocks {
        self.column_pool
            .pop()
            .unwrap_or_else(|| ColumnBlocks::new(layout))
    }

    fn warmest_fill_worker(&mut self, group: FillTile) -> FillWorker {
        let Some((last, rest)) = self.fill_pool.split_last_mut() else {
            return FillWorker::default();
        };
        let mut best = last.cache.warm_columns(group.columns());
        for worker in rest.iter_mut().rev() {
            let candidate = worker.cache.warm_columns(group.columns());
            if candidate > best {
                mem::swap(worker, last);
                best = candidate;
            }
        }
        self.fill_pool.pop().unwrap_or_default()
    }

    fn dispatch_owed(
        &mut self,
        step: &mut Step<'_, Self>,
        ctx: &Arc<DimensionWorldgen>,
        v: ColumnPos,
        owed: Owed,
    ) {
        match owed {
            Owed::Fill => self.dispatch_fill(step, ctx, v),
            Owed::Pack => self.dispatch_pack(step, ctx, v),
            Owed::Run(rung) => {
                let Some(region) = self.store.region(v, rung) else {
                    error!(
                        ?v,
                        "a column cannot build its region from the bases of its neighbours"
                    );
                    self.fail(v);
                    return;
                };
                let starts = match ctx.decoration.structure_steps(rung) {
                    Some(steps) => {
                        let inputs = ctx.terrain.plan_inputs(&ctx.structures);
                        if let Some(starts) =
                            self.planner.starts(&inputs, v, &steps, &mut self.jobs)
                        {
                            starts
                        } else {
                            self.park(v);
                            return;
                        }
                    }
                    None => Vec::new(),
                };
                let ctx = Arc::clone(ctx);
                let mut column = self.pooled_column(ctx.terrain.layout);
                let mut buffers = self.place_pool.pop().unwrap_or_default();
                self.store.set_stage(v, Stage::Running(rung as u8));
                self.supply.spawned(TaskKind::Run);
                self.spawn(step, InFlightStage::Column(v), async move {
                    let inputs = ctx.terrain.region_inputs();
                    let deltas = run_region(
                        &inputs,
                        &ctx.decoration.support,
                        &region,
                        &mut column,
                        &mut buffers,
                        |region, feature| ctx.decoration.run(region, rung, &starts, feature),
                    );
                    StageOutput {
                        column: Some(column),
                        place_buffers: Some(buffers),
                        ..StageOutput::of(StageResult::Ran(rung, deltas))
                    }
                });
            }
            Owed::Merge(rung) => {
                let (base, deltas) = match self.store.carry_or_take_merge(v, rung) {
                    Some(RungMerge::Pending { base, deltas }) => (base, deltas),
                    Some(RungMerge::Carried) => {
                        self.climbed(v);
                        return;
                    }
                    None => return,
                };
                let ctx = Arc::clone(ctx);
                self.store.set_stage(v, Stage::Merging(rung as u8));
                self.supply.spawned(TaskKind::Merge);
                self.spawn(step, InFlightStage::Column(v), async move {
                    let merged = merge_column(
                        Arc::unwrap_or_clone(base),
                        &deltas,
                        &ctx.terrain.predicates,
                        &ctx.decoration.world_states().has_block_entity,
                    );
                    StageOutput::of(StageResult::Merged(rung, Box::new(merged)))
                });
            }
        }
    }
}
