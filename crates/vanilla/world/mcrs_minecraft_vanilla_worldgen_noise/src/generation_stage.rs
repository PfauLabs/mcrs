use bevy_tasks::{Task, TaskPool, TaskPoolBuilder};
use mcrs_engine_link::{InFlight, Step, TaskEnd, TaskOutcome};
use mcrs_minecraft_anvil::{ChunkStructures, StoredSection, StructureStart};
use mcrs_minecraft_chunk::ChunkBlocks;
use mcrs_minecraft_engine_column_lifecycle::LOADING_RINGS;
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
use mcrs_minecraft_worldgen_terrain::ColumnSpan;
use mcrs_minecraft_worldgen_terrain::cover_fill_group;
use mcrs_minecraft_worldgen_terrain::{ColumnFillError, FillGroup, FillWorker};
use mcrs_minecraft_worldgen_terrain::{ColumnPlan, PlanBuffers, PlanJob};
use mcrs_minecraft_worldgen_terrain::{GenerationPlanner, PlanResult, PlanTicket};
use mcrs_minecraft_worldgen_terrain::{fill_group_climate, fill_pooled};
use mcrs_voxel::ColumnPos;
use rustc_hash::{FxHashMap, FxHashSet};
use std::collections::BTreeSet;
use std::future::Future;
use std::iter;
use std::mem;
use std::num::NonZeroUsize;
use std::ops::Range;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tracing::{error, info_span, trace, warn};

use crate::column_supply::{ColumnSupply, Gauges, PassEnd, TaskKind, Window};
use crate::generated_ticks;
use crate::generation_input::GenerationInput;
use mcrs_minecraft_worldgen_generator::stages::DimensionWorldgen;

#[derive(Ord, PartialOrd, Eq, PartialEq, Clone, Copy, Debug)]
pub(crate) struct ColumnKey {
    pub(crate) distance_sq: i32,
    pub(crate) col: ColumnPos,
}

pub(crate) enum InFlightStage {
    Column(ColumnPos),
    Plan(PlanTicket),
}

pub(crate) enum StageResult {
    Planned(PlanResult),
    Filled(Box<FilledSnapshot>),
    Ran(usize, Vec<(ColumnPos, ColumnDelta)>),
    Merged(usize, Box<FilledSnapshot>),
}

impl StageResult {
    fn kind(&self) -> TaskKind {
        match self {
            StageResult::Planned(..) => TaskKind::Plan,
            StageResult::Filled(..) => TaskKind::Fill,
            StageResult::Ran(..) => TaskKind::Run,
            StageResult::Merged(..) => TaskKind::Merge,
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

#[derive(Clone, Debug)]
pub(crate) struct SchedulerConfig {
    pub(crate) max_in_flight: usize,
    pub(crate) max_dispatch_per_pass: usize,
    pub(crate) num_threads: NonZeroUsize,
}

pub(crate) const IN_FLIGHT_PER_THREAD: usize = 8;

pub(crate) const GENERATION_ATTEMPTS: u8 = 3;

pub(crate) fn available_threads() -> NonZeroUsize {
    std::thread::available_parallelism().unwrap_or(NonZeroUsize::MIN.saturating_add(3))
}

impl Default for SchedulerConfig {
    fn default() -> Self {
        let parallelism = available_threads();
        Self {
            max_in_flight: parallelism.get().saturating_mul(IN_FLIGHT_PER_THREAD),
            max_dispatch_per_pass: 256,
            num_threads: parallelism,
        }
    }
}

pub(crate) struct GenerationStage {
    pub(crate) ctx: Option<Arc<DimensionWorldgen>>,
    rows: Range<i32>,
    pub(crate) priority_index: FxHashMap<ColumnPos, ColumnKey>,
    pinned: FxHashSet<ColumnPos>,
    pub(crate) in_flight: InFlight<InFlightStage, Option<Task<()>>>,
    pub(crate) touched: Vec<ColumnPos>,
    pub(crate) fresh: BTreeSet<ColumnKey>,
    pub(crate) forgotten: Vec<ColumnPos>,
    pub(crate) climbed: Vec<ColumnPos>,
    unscreened: Vec<ColumnPos>,
    views: Vec<ChunkTrackingView>,
    centres: Vec<ColumnPos>,
    pub(crate) abandoned: Vec<ColumnPos>,
    pub(crate) attempts: FxHashMap<ColumnPos, u8>,
    pub(crate) failed: Vec<ColumnPos>,
    pub(crate) store: StagingStore,
    pub(crate) config: SchedulerConfig,
    pub(crate) column_pool: Vec<ColumnBlocks>,
    pub(crate) fill_pool: Vec<FillWorker>,
    pub(crate) plan_pool: Vec<PlanBuffers>,
    pub(crate) place_pool: Vec<PlaceBuffers>,
    pub(crate) planner: GenerationPlanner,
    pub(crate) parked: Vec<ColumnPos>,
    pub(crate) prefetch: Vec<ColumnKey>,
    pub(crate) pool: TaskPool,
    pub(crate) supply: ColumnSupply,
}

impl GenerationStage {
    pub(crate) fn new(config: SchedulerConfig, rows: Range<i32>) -> Self {
        let pool = TaskPoolBuilder::new()
            .thread_name("ChunkGen".to_string())
            .num_threads(config.num_threads.get())
            .build();
        Self {
            ctx: None,
            rows,
            priority_index: FxHashMap::default(),
            pinned: FxHashSet::default(),
            in_flight: InFlight::default(),
            touched: Vec::new(),
            fresh: BTreeSet::new(),
            forgotten: Vec::new(),
            climbed: Vec::new(),
            unscreened: Vec::new(),
            views: Vec::new(),
            centres: Vec::new(),
            abandoned: Vec::new(),
            attempts: FxHashMap::default(),
            failed: Vec::new(),
            store: StagingStore::default(),
            config,
            column_pool: Vec::new(),
            fill_pool: Vec::new(),
            plan_pool: Vec::new(),
            place_pool: Vec::new(),
            planner: GenerationPlanner::default(),
            parked: Vec::new(),
            prefetch: Vec::new(),
            pool,
            supply: ColumnSupply::default(),
        }
    }

    pub(crate) fn occupied(&self) -> usize {
        self.in_flight.len().saturating_add(self.parked.len())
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

    #[cfg(test)]
    pub(crate) fn is_in_flight(&self, col: ColumnPos) -> bool {
        self.store.stage(col).is_some_and(Stage::in_flight)
    }

    #[cfg(test)]
    pub(crate) fn evict(&mut self, col: ColumnPos) {
        self.store.forget(col);
        self.forgotten.push(col);
    }

    pub(crate) fn want(&mut self, col: ColumnPos, pin: GenerationPin) {
        if pin == GenerationPin::Ticket {
            self.pinned.insert(col);
        }
        if self.priority_index.contains_key(&col) {
            return;
        }
        let key = ColumnKey {
            distance_sq: min_column_distance(&col, &self.centres),
            col,
        };
        self.priority_index.insert(col, key);
        self.fresh.insert(key);
        self.prefetch.push(key);
        self.climbed.push(col);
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
            let mut abandoned = false;
            for key in stale {
                if !self.pinned.contains(&key.col) && !self.within_views(key.col, LOADING_RINGS) {
                    self.abandon(key);
                    abandoned = true;
                }
            }
            if views_moved || abandoned {
                self.evict_outside_halo();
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
        self.fresh.remove(&key);
        if self.unwant(col).is_some() {
            self.abandoned.push(col);
        }
    }

    fn unwant(&mut self, col: ColumnPos) -> Option<ColumnKey> {
        self.pinned.remove(&col);
        self.priority_index.remove(&col)
    }

    fn halo_reach(&self) -> i32 {
        let halo = i32::try_from(self.rungs())
            .unwrap_or(i32::MAX)
            .saturating_mul(2);
        LOADING_RINGS.saturating_add(halo)
    }

    fn outside_halo(&self, col: ColumnPos) -> bool {
        !self.within_views(col, self.halo_reach())
    }

    fn evict_outside_halo(&mut self) {
        let released: Vec<ColumnPos> = self
            .store
            .stages()
            .filter(|&(col, stage)| !stage.in_flight() && self.releases(col, stage))
            .map(|(col, _)| col)
            .collect();
        for col in released {
            self.store.forget(col);
        }
    }

    fn release_around(&mut self, col: ColumnPos) {
        for near in col.square(self.fill_reach()) {
            if let Some(stage) = self.store.stage(near)
                && !stage.in_flight()
                && self.releases(near, stage)
            {
                self.store.forget(near);
            }
        }
    }

    fn releases(&self, col: ColumnPos, stage: Stage) -> bool {
        let done = top_of_ladder(self.rungs());
        let owes_answer = stage >= done && stage != Stage::Delivered;
        self.outside_halo(col) && !owes_answer && !self.feeds_a_wanted_column(col)
    }

    fn reprioritize(&mut self) {
        let centres = &self.centres;
        let updates: Vec<KeyChange> = self
            .priority_index
            .iter()
            .filter_map(|(&col, &old)| {
                let distance_sq = min_column_distance(&col, centres);
                (distance_sq != old.distance_sq).then_some(KeyChange {
                    old,
                    new: ColumnKey { distance_sq, col },
                })
            })
            .collect();
        for KeyChange { old, new } in updates {
            self.priority_index.insert(new.col, new);
            if self.fresh.remove(&old) {
                self.fresh.insert(new);
            }
        }
    }

    pub(crate) fn finish_stage(&mut self, mut outcome: TaskOutcome<StageOutput>) {
        if let TaskOutcome::Finished { output, .. } = &mut outcome {
            self.supply.worked(output.result.kind(), output.work);
            let max = self.config.max_in_flight;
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
        let col = match self.in_flight.retire(outcome.id()) {
            Some(InFlightStage::Column(col)) => col,
            Some(InFlightStage::Plan(ticket)) => {
                match outcome {
                    TaskOutcome::Finished {
                        output:
                            StageOutput {
                                result: StageResult::Planned(planned),
                                ..
                            },
                        ..
                    } => self.planner.accept(planned),
                    _ => self.planner.abandon(ticket),
                }
                self.wake_parked();
                return;
            }
            None => return,
        };
        let TaskOutcome::Finished {
            output: StageOutput { result, .. },
            ..
        } = outcome
        else {
            error!(?col, "the generation of a column ended without a result");
            self.fail(col);
            return;
        };
        if let Some(stage) = self.store.stage(col)
            && self.releases(col, stage)
        {
            self.store.forget(col);
            self.forgotten.push(col);
            return;
        }
        let ticket = match &result {
            StageResult::Planned(..) => return,
            StageResult::Filled(..) => Stage::Filling,
            StageResult::Ran(rung, _) => Stage::Running(*rung as u8),
            StageResult::Merged(rung, _) => Stage::Merging(*rung as u8),
        };
        if self.store.stage(col) != Some(ticket) {
            return;
        }
        self.touched.extend(col.square(1));
        self.climbed.push(col);
        match result {
            StageResult::Planned(..) => {}
            StageResult::Filled(snapshot) => {
                self.store.insert_filled(*snapshot);
                self.store.set_stage(col, Stage::Filled);
            }
            StageResult::Ran(rung, deltas) => {
                for (target, delta) in deltas {
                    self.store.push_delta(col, rung, target, delta);
                }
                self.store.set_stage(col, Stage::Ran(rung as u8));
            }
            StageResult::Merged(rung, merged) => {
                self.store.commit_merge(col, rung, Arc::new(*merged));
            }
        }
        if self.priority_index.contains_key(&col)
            && self
                .store
                .stage(col)
                .is_some_and(|at| at >= top_of_ladder(self.rungs()))
        {
            self.release_around(col);
        }
    }

    pub(crate) fn fail(&mut self, col: ColumnPos) {
        self.store.forget(col);
        if !self.feeds_a_wanted_column(col) {
            self.attempts.remove(&col);
            return;
        }
        let attempts = self.attempts.entry(col).or_default();
        *attempts = attempts.saturating_add(1);
        if *attempts < GENERATION_ATTEMPTS {
            self.forgotten.push(col);
            return;
        }
        self.attempts.remove(&col);
        let done = top_of_ladder(self.rungs());
        for wanted in col.square(self.fill_reach()) {
            if self.store.stage(wanted).is_some_and(|at| at >= done) {
                continue;
            }
            if let Some(key) = self.unwant(wanted) {
                self.fresh.remove(&key);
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
        let done = top_of_ladder(self.rungs());
        let Self {
            ctx,
            store,
            planner,
            parked,
            forgotten,
            climbed,
            touched,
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
                forgotten.push(col);
            } else if stage.is_some_and(|at| at >= done) {
                climbed.push(col);
            } else {
                touched.push(col);
            }
            false
        });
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

    pub(crate) fn emit_generated(&mut self, step: &mut Step<'_, Self>) {
        let _span = info_span!("world::column_emit").entered();
        let done = top_of_ladder(self.rungs());
        let mut ready: Vec<ColumnKey> = self
            .climbed
            .drain(..)
            .filter_map(|col| {
                let stage = self.store.stage(col)?;
                if stage < done {
                    return None;
                }
                match self.priority_index.get(&col) {
                    Some(key) => Some(*key),
                    None => (stage != Stage::Delivered).then(|| ColumnKey {
                        distance_sq: min_column_distance(&col, &self.centres),
                        col,
                    }),
                }
            })
            .collect();
        ready.sort_unstable();
        ready.dedup();
        for key in ready {
            if self.awaits_starts(key.col) {
                if !self.parked.contains(&key.col) {
                    self.parked.push(key.col);
                }
                continue;
            }
            let started = Instant::now();
            let answer = self.take_generated(key);
            self.supply.packed(started.elapsed());
            if let Some(answer) = answer {
                step.emit(answer);
            }
        }
    }

    fn take_generated(&mut self, key: ColumnKey) -> Option<GenerationAnswer> {
        let ctx = self.ctx.as_ref()?;
        let col = key.col;
        match self.priority_index.get(&col) {
            Some(wanted) if *wanted != key => return None,
            None if self.store.stage(col) == Some(Stage::Delivered) => return None,
            _ => {}
        }
        let states = ctx.terrain.blocks.state_count();
        let Some(merged) = self.store.merged(col) else {
            self.store.forget(col);
            self.forgotten.push(col);
            return None;
        };
        let bottom = merged.layout.min_section_y();
        let sections: Option<Vec<StoredSection>> = self
            .rows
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
        let structures = structures_for(ctx, &self.planner, col);

        self.unwant(col);
        self.fresh.remove(&key);
        let block_entities = self.store.deliver(col);
        self.release_around(col);
        let stored = if let Some(sections) = sections {
            Some(stored_column(
                self.rows.start,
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
        Some(GenerationAnswer {
            column: col,
            outcome: stored.map_or(GenerationOutcome::Failed, |stored| {
                GenerationOutcome::Generated(Box::new(stored))
            }),
        })
    }
}

fn structures_for(
    ctx: &DimensionWorldgen,
    planner: &GenerationPlanner,
    column: ColumnPos,
) -> ChunkStructures {
    let index = &*ctx.structures;
    let inputs = ctx.terrain.plan_inputs(index);
    let Some(starts) = planner.reaching(&inputs, column) else {
        error!(
            ?column,
            "the structure starts of a delivered column were not planned"
        );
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
    old: ColumnKey,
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
}

impl Owed {
    fn reach(self, rungs: usize) -> i32 {
        let rung_reach = |rung: usize| ladder_reach(rungs.saturating_sub(rung.saturating_add(1)));
        match self {
            Owed::Fill => ladder_reach(rungs),
            Owed::Run(rung) => rung_reach(rung).saturating_add(1),
            Owed::Merge(rung) => rung_reach(rung),
        }
    }
}

fn owed(store: &StagingStore, v: ColumnPos, rungs: usize) -> Option<Owed> {
    let owed = match store.stage(v) {
        None => return Some(Owed::Fill),
        Some(Stage::Filled) if rungs > 0 => Owed::Run(0),
        Some(Stage::Merged(rung)) if usize::from(rung) + 1 < rungs => {
            Owed::Run(usize::from(rung) + 1)
        }
        Some(Stage::Ran(rung)) => Owed::Merge(usize::from(rung)),
        _ => return None,
    };
    let stage = store.stage(v)?;
    store.neighbourhood_reached(v, stage).then_some(owed)
}

struct GroupFill {
    col: ColumnPos,
    group: usize,
    plan: ColumnPlan,
    end: TaskEnd<StageOutput>,
}

struct DispatchBatch<'a> {
    ctx: &'a Arc<DimensionWorldgen>,
    fills: Vec<(ColumnPos, ColumnPlan)>,
    jobs: Vec<PlanJob>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pass {
    Going,
    Spent,
}

impl mcrs_engine_link::Stage for GenerationStage {
    const NAME: &'static str = "ColumnGen";

    type Input = GenerationInput;
    type Output = GenerationAnswer;
    type TaskOutput = StageOutput;

    fn receive(&mut self, input: GenerationInput) {
        let started = Instant::now();
        self.receive_input(input);
        self.supply.busy(started, Instant::now());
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
            parked,
            fresh,
            touched,
            forgotten,
            climbed,
            store,
            config,
            ..
        } = self;
        supply.close(ended, window, || Gauges {
            workers: config.num_threads.get(),
            slots: config.max_in_flight,
            in_flight: in_flight.len(),
            parked: parked.len(),
            fresh: fresh.len(),
            touched: touched.len(),
            forgotten: forgotten.len(),
            climbed: climbed.len(),
            staged: store.len(),
            staged_bytes: store.bytes_held(),
        });
    }

    fn has_work(&self) -> bool {
        let dispatchable = self.ctx.is_some()
            && self.occupied() < self.config.max_in_flight
            && !(self.forgotten.is_empty() && self.touched.is_empty() && self.fresh.is_empty());
        dispatchable
            || !self.abandoned.is_empty()
            || !self.failed.is_empty()
            || !self.climbed.is_empty()
    }

    fn is_idle(&self) -> bool {
        self.priority_index.is_empty()
            && self.in_flight.is_empty()
            && self.abandoned.is_empty()
            && self.failed.is_empty()
    }
}

impl GenerationStage {
    fn receive_input(&mut self, input: GenerationInput) {
        match input {
            GenerationInput::Context(ctx) => {
                self.ctx = Some(Arc::new(*ctx));
                self.planner.reset();
                self.wake_parked();
            }
            GenerationInput::Want { column, pin } => self.want(column, pin),
            GenerationInput::Views(views) => self.screen(views),
            GenerationInput::Centres(centres) => self.centre(centres),
        }
    }

    fn step_once(&mut self, step: &mut Step<'_, Self>) {
        for column in self.abandoned.drain(..) {
            step.emit(GenerationAnswer {
                column,
                outcome: GenerationOutcome::Missing,
            });
        }
        for column in self.failed.drain(..) {
            step.emit(GenerationAnswer {
                column,
                outcome: GenerationOutcome::Failed,
            });
        }
        self.dispatch(step);
        self.emit_generated(step);
        self.retain_plans();
        self.release_attempts();
    }

    fn dispatch(&mut self, step: &mut Step<'_, Self>) {
        let Some(ctx) = self.ctx.clone() else {
            return;
        };
        let _span = info_span!("world::column_dispatch").entered();
        let started = Instant::now();
        let budget = self
            .config
            .max_in_flight
            .saturating_sub(self.occupied())
            .min(self.config.max_dispatch_per_pass);
        let mut remaining = budget;
        let mut batch = DispatchBatch {
            ctx: &ctx,
            fills: Vec::new(),
            jobs: Vec::new(),
        };
        self.prefetch_plans(&ctx, &mut batch.jobs);
        if self.continue_ladders(step, &mut batch, &mut remaining) == Pass::Going {
            self.walk_fresh(step, &mut batch, &mut remaining);
        }
        self.spawn_fills(step, &mut batch);
        for job in batch.jobs {
            self.spawn_plan(step, &ctx, job);
        }
        let pass = PassEnd {
            budget,
            remaining,
            waiting: self
                .forgotten
                .len()
                .saturating_add(self.touched.len())
                .saturating_add(self.fresh.len()),
            parked: self.parked.len(),
        };
        self.supply.dispatched(started, Instant::now(), &pass);
        if remaining < budget {
            trace!(
                dispatched = budget - remaining,
                staged = self.store.len(),
                in_flight = self.in_flight.len(),
                "dispatched column stages"
            );
        }
    }

    fn prefetch_plans(&mut self, ctx: &DimensionWorldgen, jobs: &mut Vec<PlanJob>) {
        let inputs = ctx.terrain.plan_inputs(&ctx.structures);
        let reach = self.fill_reach();
        self.prefetch.sort_unstable();
        for key in self.prefetch.drain(..) {
            self.planner
                .prefetch(&inputs, ColumnSpan::around(key.col, reach), jobs);
        }
    }

    fn spawn<F>(&mut self, step: &mut Step<'_, Self>, col: ColumnPos, stage: Stage, work: F)
    where
        F: Future<Output = Option<StageOutput>> + Send + 'static,
    {
        let end = step.begin_task();
        let id = end.id();
        let task = self.pool.spawn(async move {
            let started = Instant::now();
            if let Some(mut output) = work.await {
                output.work = started.elapsed();
                end.finish(output);
            }
        });
        self.supply.spawned(match stage {
            Stage::Merging(_) => TaskKind::Merge,
            _ => TaskKind::Run,
        });
        self.store.set_stage(col, stage);
        self.in_flight
            .push(id, InFlightStage::Column(col), Some(task));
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
                result: StageResult::Planned(planned),
                column: None,
                fill_worker: None,
                plan_buffers: Some(worker),
                place_buffers: None,
                work: started.elapsed(),
            });
        });
        self.supply.spawned(TaskKind::Plan);
        self.in_flight
            .push(id, InFlightStage::Plan(ticket), Some(task));
    }

    fn plan_fill(
        &mut self,
        ctx: &DimensionWorldgen,
        col: ColumnPos,
        jobs: &mut Vec<PlanJob>,
    ) -> Option<ColumnPlan> {
        let inputs = ctx.terrain.plan_inputs(&ctx.structures);
        self.planner.fill(&inputs, col, fill_group_span(col), jobs)
    }

    fn spawn_fill_groups(
        &mut self,
        step: &mut Step<'_, Self>,
        ctx: &Arc<DimensionWorldgen>,
        groups: Vec<Vec<(ColumnPos, ColumnPlan)>>,
    ) {
        let mut fills = Vec::with_capacity(groups.iter().map(Vec::len).sum());
        let mut stages = Vec::with_capacity(fills.capacity());
        for (at, mut group) in groups.into_iter().enumerate() {
            group.sort_unstable_by_key(|(col, _)| (col.x, col.z));
            for (col, plan) in group {
                let end = step.begin_task();
                stages.push((end.id(), InFlightStage::Column(col)));
                fills.push(GroupFill {
                    col,
                    group: at,
                    plan,
                    end,
                });
            }
        }
        let ctx = Arc::clone(ctx);
        let mut worker = Some(self.warmest_fill_worker(&fills));
        let mut column = Some(self.pooled_column(ctx.terrain.layout));
        self.supply.spawned_fill(fills.len());
        let mut task = Some(self.pool.spawn(async move {
            let mut started = Instant::now();
            let mut fill_group = FillGroup::default();
            let mut current = None;
            let mut sampled = true;
            let mut fills = fills.into_iter();
            while let Some(fill) = fills.next() {
                let (Some(pooled), Some(blocks)) = (worker.as_mut(), column.as_mut()) else {
                    break;
                };
                if current != Some(fill.group) {
                    current = Some(fill.group);
                    let group = || {
                        let rest = fills.as_slice().iter();
                        let rest = rest.take_while(|next| next.group == fill.group);
                        iter::once(fill.col).chain(rest.map(|next| next.col))
                    };
                    let covered =
                        fill_group_climate(&ctx.terrain, group(), &mut pooled.buffers.climate)
                            .and_then(|climate| {
                                fill_group.climate = climate;
                                fill_group.cells = AquiferCells::default();
                                cover_fill_group(
                                    &ctx.terrain.terrain,
                                    group(),
                                    &mut fill_group.cells,
                                )
                                .map_err(ColumnFillError::from)
                            });
                    sampled = match covered {
                        Ok(()) => true,
                        Err(err) => {
                            error!(
                                x = fill.col.x,
                                z = fill.col.z,
                                %err,
                                "a fill group has no climate"
                            );
                            false
                        }
                    };
                }
                if !sampled {
                    continue;
                }
                match fill_pooled(
                    &ctx.terrain,
                    &ctx.structures,
                    fill.col,
                    fill.plan,
                    &mut fill_group,
                    blocks,
                    pooled,
                ) {
                    Ok(snapshot) => {
                        let last = fills.len() == 0;
                        let ended = Instant::now();
                        fill.end.finish(StageOutput {
                            result: StageResult::Filled(Box::new(snapshot)),
                            column: if last { column.take() } else { None },
                            fill_worker: if last { worker.take() } else { None },
                            plan_buffers: None,
                            place_buffers: None,
                            work: ended.saturating_duration_since(started),
                        });
                        started = ended;
                    }
                    Err(err) => {
                        error!(
                            x = fill.col.x,
                            z = fill.col.z,
                            %err,
                            "a column cannot be filled"
                        );
                    }
                }
            }
        }));
        let last = stages.len().saturating_sub(1);
        for (at, (id, stage)) in stages.into_iter().enumerate() {
            let handle = if at == last { task.take() } else { None };
            self.in_flight.push(id, stage, handle);
        }
    }

    fn pooled_column(&mut self, layout: ColumnLayout) -> ColumnBlocks {
        self.column_pool
            .pop()
            .unwrap_or_else(|| ColumnBlocks::new(layout))
    }

    fn warmest_fill_worker(&mut self, fills: &[GroupFill]) -> FillWorker {
        let Some((last, rest)) = self.fill_pool.split_last_mut() else {
            return FillWorker::default();
        };
        let mut best = last.cache.warm_columns(fills.iter().map(|fill| fill.col));
        for worker in rest.iter_mut().rev() {
            let candidate = worker.cache.warm_columns(fills.iter().map(|fill| fill.col));
            if candidate > best {
                mem::swap(worker, last);
                best = candidate;
            }
        }
        self.fill_pool.pop().unwrap_or_default()
    }

    fn continue_ladders(
        &mut self,
        step: &mut Step<'_, Self>,
        batch: &mut DispatchBatch<'_>,
        remaining: &mut usize,
    ) -> Pass {
        let mut worklist = std::mem::take(&mut self.forgotten);
        let fills = worklist.len();
        worklist.append(&mut self.touched);
        let rungs = batch.ctx.decoration.rung_count();
        let done = top_of_ladder(rungs);
        let mut at = 0;
        while let Some(&v) = worklist.get(at) {
            at += 1;
            let owed = owed(&self.store, v, rungs);
            let owed = match owed {
                Some(Owed::Fill) if at > fills => continue,
                Some(owed) => owed,
                None => continue,
            };
            if !self.wanted_within(v, owed.reach(rungs), done) {
                continue;
            }
            if *remaining == 0 {
                let rest = at - 1;
                let split = fills.max(rest);
                self.forgotten
                    .extend_from_slice(worklist.get(rest..split).unwrap_or_default());
                self.touched
                    .extend_from_slice(worklist.get(split..).unwrap_or_default());
                return Pass::Spent;
            }
            self.dispatch_owed(step, batch, remaining, v, owed);
            worklist.append(&mut self.touched);
        }
        Pass::Going
    }

    fn walk_fresh(
        &mut self,
        step: &mut Step<'_, Self>,
        batch: &mut DispatchBatch<'_>,
        remaining: &mut usize,
    ) {
        while let Some(&key) = self.fresh.first() {
            if self.walk_shell(step, batch, remaining, key.col) == Pass::Spent {
                return;
            }
            self.fresh.remove(&key);
        }
    }

    fn walk_shell(
        &mut self,
        step: &mut Step<'_, Self>,
        batch: &mut DispatchBatch<'_>,
        remaining: &mut usize,
        u: ColumnPos,
    ) -> Pass {
        let rungs = batch.ctx.decoration.rung_count();
        if self
            .store
            .stage(u)
            .is_some_and(|at| at >= top_of_ladder(rungs))
        {
            return Pass::Going;
        }
        for v in u.square(Owed::Fill.reach(rungs)) {
            let Some(owed) = owed(&self.store, v, rungs) else {
                continue;
            };
            if v.chebyshev_distance(u) > owed.reach(rungs) {
                continue;
            }
            if *remaining == 0 {
                return Pass::Spent;
            }
            self.dispatch_owed(step, batch, remaining, v, owed);
        }
        Pass::Going
    }

    fn spawn_fills(&mut self, step: &mut Step<'_, Self>, batch: &mut DispatchBatch<'_>) {
        let ctx = batch.ctx;
        let rungs = ctx.decoration.rung_count();
        let done = top_of_ladder(rungs);
        let side = 1 << FILL_GROUP_SHIFT;
        let mut fills = std::mem::take(&mut batch.fills);
        if self.in_flight.len() + fills.len() <= self.config.num_threads.get() {
            for fill in fills {
                self.spawn_fill_groups(step, ctx, vec![vec![fill]]);
            }
            return;
        }
        let mut groups = Vec::new();
        while let Some(&(nearest, _)) = fills.first() {
            let (group_x, group_z) = fill_group(nearest);
            let mut group: Vec<(ColumnPos, ColumnPlan)> = fills
                .extract_if(.., |(col, _)| fill_group(*col) == (group_x, group_z))
                .collect();
            for x in 0..side {
                for z in 0..side {
                    let col = ColumnPos::new(
                        (group_x << FILL_GROUP_SHIFT) + x,
                        (group_z << FILL_GROUP_SHIFT) + z,
                    );
                    if owed(&self.store, col, rungs) == Some(Owed::Fill)
                        && self.wanted_within(col, Owed::Fill.reach(rungs), done)
                        && let Some(plan) = self.plan_fill(ctx, col, &mut batch.jobs)
                    {
                        self.store.set_stage(col, Stage::Filling);
                        group.push((col, plan));
                    }
                }
            }
            groups.push(group);
        }
        let threads = self.config.num_threads;
        let per_task = groups.len() / threads + usize::from(groups.len() % threads != 0);
        let mut groups = groups.into_iter();
        while groups.len() > 0 {
            let batch: Vec<Vec<(ColumnPos, ColumnPlan)>> = groups.by_ref().take(per_task).collect();
            self.spawn_fill_groups(step, ctx, batch);
        }
    }

    fn dispatch_owed(
        &mut self,
        step: &mut Step<'_, Self>,
        batch: &mut DispatchBatch<'_>,
        remaining: &mut usize,
        v: ColumnPos,
        owed: Owed,
    ) {
        let ctx = batch.ctx;
        match owed {
            Owed::Fill => {
                if let Some(plan) = self.plan_fill(ctx, v, &mut batch.jobs) {
                    self.store.set_stage(v, Stage::Filling);
                    batch.fills.push((v, plan));
                } else {
                    self.store.set_stage(v, Stage::Planning);
                    self.park(v);
                }
            }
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
                            self.planner.starts(&inputs, v, &steps, &mut batch.jobs)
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
                self.spawn(step, v, Stage::Running(rung as u8), async move {
                    let inputs = ctx.terrain.region_inputs();
                    let deltas = run_region(
                        &inputs,
                        &ctx.decoration.support,
                        &region,
                        &mut column,
                        &mut buffers,
                        |region, feature| ctx.decoration.run(region, rung, &starts, feature),
                    );
                    Some(StageOutput {
                        result: StageResult::Ran(rung, deltas),
                        column: Some(column),
                        fill_worker: None,
                        plan_buffers: None,
                        place_buffers: Some(buffers),
                        work: Duration::ZERO,
                    })
                });
            }
            Owed::Merge(rung) => {
                let (base, deltas) = match self.store.carry_or_take_merge(v, rung) {
                    Some(RungMerge::Pending { base, deltas }) => (base, deltas),
                    Some(RungMerge::Carried) => {
                        self.touched.extend(v.square(1));
                        self.climbed.push(v);
                        return;
                    }
                    None => return,
                };
                let ctx = Arc::clone(ctx);
                self.spawn(step, v, Stage::Merging(rung as u8), async move {
                    let merged = merge_column(
                        Arc::unwrap_or_clone(base),
                        &deltas,
                        &ctx.terrain.predicates,
                        &ctx.decoration.world_states().has_block_entity,
                    );
                    Some(StageOutput {
                        result: StageResult::Merged(rung, Box::new(merged)),
                        column: None,
                        fill_worker: None,
                        plan_buffers: None,
                        place_buffers: None,
                        work: Duration::ZERO,
                    })
                });
            }
        }
        *remaining = remaining.saturating_sub(1);
    }
}
