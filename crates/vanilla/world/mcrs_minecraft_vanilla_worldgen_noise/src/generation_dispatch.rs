use std::future::Future;
use std::iter;
use std::sync::Arc;

use mcrs_engine_link::{Step, TaskEnd, TaskOutcome};
use mcrs_minecraft_engine_columns::{GenerationAnswer, GenerationOutcome};
use mcrs_minecraft_worldgen_aquifer::aquifer_cells::AquiferCells;
use mcrs_minecraft_worldgen_density::program::Workspace;
use mcrs_minecraft_worldgen_staging::{Decoration, Stage, StagingStore, merge_column, run_region};
use mcrs_minecraft_worldgen_terrain::ColumnSpan;
use mcrs_minecraft_worldgen_terrain::TerrainScratch;
use mcrs_minecraft_worldgen_terrain::cover_fill_group;
use mcrs_minecraft_worldgen_terrain::{ColumnPlan, PlanJob};
use mcrs_minecraft_worldgen_terrain::{fill_group_climate, fill_pooled};
use mcrs_voxel::ColumnPos;
use tracing::{error, trace};

use crate::generation_input::{GenerationInput, NoiseContext};
use crate::generation_stage::{
    FILL_GROUP_SHIFT, GenerationStage, InFlightStage, StageOutput, StageResult, StageScratch,
    fill_group, fill_group_span, ladder_reach, top_of_ladder,
};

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

struct GroupFill<D: Decoration> {
    col: ColumnPos,
    group: usize,
    plan: ColumnPlan,
    end: TaskEnd<StageOutput<D>>,
}

struct DispatchBatch<'a, D> {
    ctx: &'a NoiseContext<D>,
    fills: Vec<(ColumnPos, ColumnPlan)>,
    jobs: Vec<PlanJob>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pass {
    Going,
    Spent,
}

impl<D: Decoration> mcrs_engine_link::Stage for GenerationStage<D> {
    const NAME: &'static str = "ColumnGen";

    type Input = GenerationInput<D>;
    type Output = GenerationAnswer;
    type TaskOutput = StageOutput<D>;

    fn receive(&mut self, input: GenerationInput<D>) {
        match input {
            GenerationInput::Context(ctx) => {
                self.ctx = Some(*ctx);
                self.planner.reset();
                self.wake_parked();
            }
            GenerationInput::Want { column, pin } => self.want(column, pin),
            GenerationInput::Views(views) => self.screen(views),
        }
    }

    fn finish(&mut self, outcome: TaskOutcome<StageOutput<D>>) {
        self.finish_stage(outcome);
    }

    fn step(&mut self, step: &mut Step<'_, Self>) {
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

impl<D: Decoration> GenerationStage<D> {
    fn dispatch(&mut self, step: &mut Step<'_, Self>) {
        let Some(ctx) = self.ctx.clone() else {
            return;
        };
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
        if remaining < budget {
            trace!(
                dispatched = budget - remaining,
                staged = self.store.len(),
                in_flight = self.in_flight.len(),
                "dispatched column stages"
            );
        }
    }

    fn prefetch_plans(&mut self, ctx: &NoiseContext<D>, jobs: &mut Vec<PlanJob>) {
        let Some(inputs) = ctx.terrain.plan_inputs(ctx.structures.as_deref()) else {
            return;
        };
        let reach = self.fill_reach();
        self.prefetch.sort_unstable();
        for key in self.prefetch.drain(..) {
            self.planner
                .prefetch(&inputs, ColumnSpan::around(key.col, reach), jobs);
        }
    }

    fn spawn<F>(&mut self, step: &mut Step<'_, Self>, col: ColumnPos, stage: Stage, work: F)
    where
        F: Future<Output = StageOutput<D>> + Send + 'static,
    {
        let end = step.begin_task();
        let id = end.id();
        let task = self.pool.spawn(async move {
            end.finish(work.await);
        });
        self.store.set_stage(col, stage);
        self.in_flight
            .push(id, InFlightStage::Column(col), Some(task));
    }

    fn spawn_plan(&mut self, step: &mut Step<'_, Self>, ctx: &NoiseContext<D>, job: PlanJob) {
        let end = step.begin_task();
        let id = end.id();
        let ticket = job.ticket();
        let ctx = ctx.clone();
        let task = self.pool.spawn(async move {
            if let Some(inputs) = ctx.terrain.plan_inputs(ctx.structures.as_deref()) {
                let planned = job.run(&inputs, &mut Workspace::new());
                end.finish(StageOutput {
                    result: StageResult::Planned(planned),
                    scratch: None,
                });
            }
        });
        self.in_flight
            .push(id, InFlightStage::Plan(ticket), Some(task));
    }

    fn plan_fill(
        &mut self,
        ctx: &NoiseContext<D>,
        col: ColumnPos,
        jobs: &mut Vec<PlanJob>,
    ) -> Option<ColumnPlan> {
        match ctx.terrain.plan_inputs(ctx.structures.as_deref()) {
            Some(inputs) => self.planner.fill(&inputs, col, fill_group_span(col), jobs),
            None => Some(ColumnPlan::default()),
        }
    }

    fn spawn_fill_groups(
        &mut self,
        step: &mut Step<'_, Self>,
        ctx: &NoiseContext<D>,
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
        let ctx = ctx.clone();
        let mut scratch = Some(self.warmest_fill_scratch(&fills));
        let mut task = Some(self.pool.spawn(async move {
            let mut climate = None;
            let mut cells = AquiferCells::default();
            let mut current = None;
            let mut fills = fills.into_iter();
            while let Some(fill) = fills.next() {
                let Some(pooled) = scratch.as_mut() else {
                    break;
                };
                if current != Some(fill.group) {
                    current = Some(fill.group);
                    let group = || {
                        let rest = fills.as_slice().iter();
                        let rest = rest.take_while(|next| next.group == fill.group);
                        iter::once(fill.col).chain(rest.map(|next| next.col))
                    };
                    climate = fill_group_climate(&ctx.terrain, group());
                    cells = AquiferCells::default();
                    if let Some(terrain) = ctx.terrain.terrain.as_deref() {
                        cover_fill_group(terrain, group(), &mut cells);
                    }
                }
                if let Some(snapshot) = fill_pooled(
                    &ctx.terrain,
                    ctx.structures.as_deref(),
                    fill.col,
                    fill.plan,
                    climate.as_ref(),
                    &mut cells,
                    pooled,
                ) {
                    let last = fills.len() == 0;
                    fill.end.finish(StageOutput {
                        result: StageResult::Filled(Box::new(snapshot)),
                        scratch: if last {
                            scratch
                                .take()
                                .map(|pooled| StageScratch::Fill(Box::new(pooled)))
                        } else {
                            None
                        },
                    });
                }
            }
        }));
        let last = stages.len().saturating_sub(1);
        for (at, (id, stage)) in stages.into_iter().enumerate() {
            let handle = if at == last { task.take() } else { None };
            self.in_flight.push(id, stage, handle);
        }
    }

    fn warmest_fill_scratch(&mut self, fills: &[GroupFill<D>]) -> TerrainScratch {
        let columns = || fills.iter().map(|fill| fill.col);
        let warmest = self
            .fill_scratches
            .iter()
            .map(|scratch| scratch.warm_columns(columns()))
            .enumerate()
            .max_by_key(|&(_, warm)| warm)
            .map(|(at, _)| at);
        warmest
            .map(|at| self.fill_scratches.swap_remove(at))
            .unwrap_or_default()
    }

    fn continue_ladders(
        &mut self,
        step: &mut Step<'_, Self>,
        batch: &mut DispatchBatch<'_, D>,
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
        batch: &mut DispatchBatch<'_, D>,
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
        batch: &mut DispatchBatch<'_, D>,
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

    fn spawn_fills(&mut self, step: &mut Step<'_, Self>, batch: &mut DispatchBatch<'_, D>) {
        let ctx = batch.ctx;
        let rungs = ctx.decoration.rung_count();
        let done = top_of_ladder(rungs);
        let side = 1 << FILL_GROUP_SHIFT;
        let mut fills = std::mem::take(&mut batch.fills);
        if self.in_flight.len() + fills.len() <= self.config.num_threads {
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
        let per_task = groups.len().div_ceil(self.config.num_threads.max(1));
        let mut groups = groups.into_iter();
        while groups.len() > 0 {
            let batch: Vec<Vec<(ColumnPos, ColumnPlan)>> = groups.by_ref().take(per_task).collect();
            self.spawn_fill_groups(step, ctx, batch);
        }
    }

    fn dispatch_owed(
        &mut self,
        step: &mut Step<'_, Self>,
        batch: &mut DispatchBatch<'_, D>,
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
                let starts = match (
                    ctx.terrain.plan_inputs(ctx.structures.as_deref()),
                    ctx.decoration.structure_steps(rung),
                ) {
                    (Some(inputs), Some(steps)) => {
                        if let Some(starts) =
                            self.planner.starts(&inputs, v, &steps, &mut batch.jobs)
                        {
                            starts
                        } else {
                            self.park(v);
                            return;
                        }
                    }
                    _ => Vec::new(),
                };
                let ctx = ctx.clone();
                let mut scratch = self.run_scratches.pop().unwrap_or_default();
                self.spawn(step, v, Stage::Running(rung as u8), async move {
                    let deltas = run_region(
                        &ctx.region,
                        &ctx.decoration,
                        &region,
                        rung,
                        &starts,
                        &mut scratch,
                    );
                    StageOutput {
                        result: StageResult::Ran(rung, deltas),
                        scratch: Some(StageScratch::Run(Box::new(scratch))),
                    }
                });
            }
            Owed::Merge(rung) => {
                let Some(base) = self.store.base(v, rung).cloned() else {
                    return;
                };
                let deltas = self.store.deltas(v, rung);
                if deltas
                    .iter()
                    .all(|delta| delta.writes.is_empty() && delta.block_entities.is_empty())
                {
                    self.store.insert_staged(v, rung, base);
                    self.store.set_stage(v, Stage::Merged(rung as u8));
                    self.touched.extend(v.square(1));
                    self.climbed.push(v);
                    return;
                }
                self.store.release_base(v, rung);
                let predicates = ctx.terrain.predicates.clone();
                let decoration = ctx.decoration.clone();
                self.spawn(step, v, Stage::Merging(rung as u8), async move {
                    let merged = merge_column(
                        Arc::unwrap_or_clone(base),
                        &deltas,
                        &predicates,
                        decoration
                            .world_states()
                            .map(|world| &world.has_block_entity),
                    );
                    StageOutput {
                        result: StageResult::Merged(rung, Box::new(merged)),
                        scratch: None,
                    }
                });
            }
        }
        *remaining = remaining.saturating_sub(1);
    }
}
