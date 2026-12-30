use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::time::{Duration, Instant};

use bevy_ecs::component::Component;
use bevy_ecs::system::Query;
use bevy_tasks::{AsyncComputeTaskPool, Task, TaskPool};
use mcrs_engine_link::{InFlight, Link, Stage, StageHost, Step, TaskOutcome};
use mcrs_minecraft_core::Baked;
use mcrs_minecraft_engine_columns::{GenerationAnswer, GenerationOutcome};
use mcrs_minecraft_heightmap::HeightmapPredicates;
use mcrs_minecraft_volume::ColumnLayout;
use mcrs_minecraft_worldgen_column::{ColumnDraft, ColumnGenerator};
use mcrs_voxel::ColumnPos;
use tracing::error;

use crate::column_answers::ColumnAnswers;
use crate::column_requests::ColumnRequests;

#[derive(Component)]
pub(crate) struct ColumnDriver<G: ColumnGenerator> {
    link: Link<ColumnStage<G>>,
}

impl<G: ColumnGenerator> ColumnDriver<G> {
    pub(crate) fn new(plan: G::Plan, tables: ColumnTables, host: StageHost<'_>) -> Self {
        let stage = ColumnStage {
            inputs: ColumnInputs {
                plan: Baked::new(plan),
                tables: Baked::new(tables),
            },
            wanted: BinaryHeap::new(),
            received: 0,
            running: InFlight::default(),
            dealt: Vec::new(),
            spare: Vec::new(),
            held: Vec::new(),
            answers: Vec::new(),
        };
        Self {
            link: Link::new(stage, host),
        }
    }
}

pub(crate) struct ColumnTables {
    pub(crate) layout: ColumnLayout,
    pub(crate) states: usize,
    pub(crate) predicates: HeightmapPredicates,
    pub(crate) biome: u8,
}

struct ColumnInputs<G: ColumnGenerator> {
    plan: Baked<G::Plan>,
    tables: Baked<ColumnTables>,
}

impl<G: ColumnGenerator> ColumnInputs<G> {
    fn share(&self) -> Self {
        Self {
            plan: self.plan.clone(),
            tables: self.tables.clone(),
        }
    }

    fn generate(&self, column: ColumnPos, draft: &mut ColumnDraft) -> GenerationAnswer {
        draft.begin(column, self.tables.biome);
        G::column(&self.plan, column, draft);
        let outcome = match draft.finish(self.tables.states, &self.tables.predicates) {
            Ok(stored) => GenerationOutcome::Generated(stored),
            Err(error) => {
                error!(generator = %G::TYPE, ?column, %error, "a column was not generated");
                GenerationOutcome::Failed
            }
        };
        GenerationAnswer { column, outcome }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Wanted {
    order: u64,
    column: ColumnPos,
}

struct Batch {
    draft: ColumnDraft,
    wanted: Vec<Wanted>,
    answers: Vec<GenerationAnswer>,
}

impl Batch {
    fn run<G: ColumnGenerator>(&mut self, inputs: &ColumnInputs<G>) {
        let started = Instant::now();
        let mut done = 0;
        for wanted in &self.wanted {
            self.answers
                .push(inputs.generate(wanted.column, &mut self.draft));
            done += 1;
            if started.elapsed() >= TASK_BUDGET {
                break;
            }
        }
        self.wanted.drain(..done);
    }
}

const TASK_BUDGET: Duration = Duration::from_millis(4);
const TASKS_PER_THREAD: usize = 2;

struct ColumnStage<G: ColumnGenerator> {
    inputs: ColumnInputs<G>,
    wanted: BinaryHeap<Reverse<Wanted>>,
    received: u64,
    running: InFlight<Vec<Wanted>, Task<()>>,
    dealt: Vec<Batch>,
    spare: Vec<Batch>,
    held: Vec<Vec<Wanted>>,
    answers: Vec<GenerationAnswer>,
}

impl<G: ColumnGenerator> ColumnStage<G> {
    fn batch(&mut self) -> Batch {
        self.spare.pop().unwrap_or_else(|| Batch {
            draft: ColumnDraft::new(self.inputs.tables.layout),
            wanted: Vec::new(),
            answers: Vec::new(),
        })
    }

    fn take_back(&mut self, mut batch: Batch) {
        self.wanted.extend(batch.wanted.drain(..).map(Reverse));
        self.answers.append(&mut batch.answers);
        self.spare.push(batch);
    }

    fn free_tasks(&self, pool: &TaskPool) -> usize {
        let limit = pool.thread_num().max(1).saturating_mul(TASKS_PER_THREAD);
        limit.saturating_sub(self.running.len())
    }

    fn share_out(&mut self, pool: &TaskPool, step: &mut Step<'_, Self>) {
        let tasks = self.free_tasks(pool).min(self.wanted.len());
        for _ in 0..tasks {
            let batch = self.batch();
            self.dealt.push(batch);
        }
        while !self.dealt.is_empty() && !self.wanted.is_empty() {
            for batch in &mut self.dealt {
                batch
                    .wanted
                    .extend(self.wanted.pop().map(|Reverse(wanted)| wanted));
            }
        }
        for mut batch in self.dealt.drain(..) {
            let mut held = self.held.pop().unwrap_or_default();
            held.extend_from_slice(&batch.wanted);
            let inputs = self.inputs.share();
            let end = step.begin_task();
            let id = end.id();
            let task = pool.spawn(async move {
                batch.run(&inputs);
                end.finish(batch);
            });
            self.running.push(id, held, task);
        }
    }

    fn generate_here(&mut self) {
        let mut batch = self.batch();
        while let Some(Reverse(wanted)) = self.wanted.pop() {
            batch
                .answers
                .push(self.inputs.generate(wanted.column, &mut batch.draft));
        }
        self.take_back(batch);
    }
}

impl<G: ColumnGenerator> Stage for ColumnStage<G> {
    const NAME: &'static str = "column generation";

    type Input = ColumnPos;
    type Output = GenerationAnswer;
    type TaskOutput = Batch;

    fn receive(&mut self, column: ColumnPos) {
        self.wanted.push(Reverse(Wanted {
            order: self.received,
            column,
        }));
        self.received = self.received.wrapping_add(1);
    }

    fn finish(&mut self, outcome: TaskOutcome<Batch>) {
        let held = self.running.retire(outcome.id());
        let dropped = matches!(outcome, TaskOutcome::Dropped { .. });
        if let TaskOutcome::Finished { output, .. } = outcome {
            self.take_back(output);
        }
        if let Some(mut held) = held {
            if dropped {
                self.answers
                    .extend(held.iter().map(|wanted| GenerationAnswer {
                        column: wanted.column,
                        outcome: GenerationOutcome::Failed,
                    }));
            }
            held.clear();
            self.held.push(held);
        }
    }

    fn step(&mut self, step: &mut Step<'_, Self>) {
        match AsyncComputeTaskPool::try_get() {
            Some(pool) => self.share_out(pool, step),
            None => self.generate_here(),
        }
        for answer in self.answers.drain(..) {
            step.emit(answer);
        }
    }

    fn has_work(&self) -> bool {
        let has_room = AsyncComputeTaskPool::try_get().is_none_or(|pool| self.free_tasks(pool) > 0);
        (!self.wanted.is_empty() && has_room) || !self.answers.is_empty()
    }

    fn is_idle(&self) -> bool {
        self.wanted.is_empty() && self.answers.is_empty() && self.running.is_empty()
    }
}

pub(crate) fn request_columns<G: ColumnGenerator>(
    mut generation: Query<(&mut ColumnDriver<G>, &mut ColumnRequests)>,
) {
    for (mut driver, mut requests) in &mut generation {
        for column in requests.take_new_columns() {
            driver.link.send(column);
        }
    }
}

pub(crate) fn collect_columns<G: ColumnGenerator>(
    mut generation: Query<(&mut ColumnDriver<G>, &mut ColumnAnswers)>,
) {
    for (mut driver, mut answers) in &mut generation {
        answers.extend(driver.link.outputs());
    }
}
