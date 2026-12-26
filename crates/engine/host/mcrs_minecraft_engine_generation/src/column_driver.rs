use std::collections::VecDeque;

use bevy_ecs::component::Component;
use bevy_ecs::system::Query;
use bevy_tasks::{AsyncComputeTaskPool, Task};
use mcrs_engine_link::{InFlight, Link, Placement, Stage, Step, TaskOutcome};
use mcrs_minecraft_anvil::{ChunkStructures, ColumnTicks, StoredColumn, StoredSection};
use mcrs_minecraft_chunk::ChunkBlocks;
use mcrs_minecraft_core::Baked;
use mcrs_minecraft_engine_columns::{GenerationAnswer, GenerationOutcome};
use mcrs_minecraft_engine_section::section_states;
use mcrs_minecraft_heightmap::{HeightmapPredicates, build_column_heightmaps};
use mcrs_minecraft_volume::ColumnLayout;
use mcrs_minecraft_worldgen_column::{ColumnDraft, ColumnGenerator, OutsideColumn};
use mcrs_voxel::ColumnPos;
use tracing::error;

use crate::column_answers::ColumnAnswers;
use crate::column_requests::ColumnRequests;
use crate::stored_column::stored_column;

#[derive(Component)]
pub(crate) struct ColumnDriver<G: ColumnGenerator> {
    link: Link<ColumnStage<G>>,
}

impl<G: ColumnGenerator> ColumnDriver<G> {
    pub(crate) fn new(plan: G::Plan, tables: ColumnTables) -> Self {
        let stage = ColumnStage {
            inputs: ColumnInputs {
                plan: Baked::new(plan),
                tables: Baked::new(tables),
            },
            drafts: Vec::new(),
            wanted: VecDeque::new(),
            running: InFlight::default(),
            answers: Vec::new(),
        };
        Self {
            link: Link::new(stage, Placement::Inline),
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

    fn generate(&self, column: ColumnPos, mut draft: ColumnDraft) -> GeneratedColumn {
        draft.begin(column, self.tables.biome);
        G::column(&self.plan, column, &mut draft);
        let outcome = match self.tables.store(&mut draft) {
            Ok(stored) => GenerationOutcome::Generated(Box::new(stored)),
            Err(outside) => {
                error!(generator = %G::TYPE, ?column, %outside, "a column was not generated");
                GenerationOutcome::Failed
            }
        };
        GeneratedColumn {
            draft,
            answer: GenerationAnswer { column, outcome },
        }
    }
}

impl ColumnTables {
    fn store(&self, draft: &mut ColumnDraft) -> Result<StoredColumn, OutsideColumn> {
        let sections = draft.finish()?;
        let heightmaps = build_column_heightmaps(sections, self.layout, &self.predicates);
        let sections = sections
            .drain(..)
            .flatten()
            .map(|(blocks, biomes)| {
                let blocks = ChunkBlocks::new(section_states(&blocks, self.states));
                StoredSection::new(blocks, biomes, None, None)
            })
            .collect();
        Ok(stored_column(
            self.layout.min_section_y(),
            sections,
            heightmaps,
            Vec::new(),
            ChunkStructures::default(),
            ColumnTicks::default(),
        ))
    }
}

struct GeneratedColumn {
    draft: ColumnDraft,
    answer: GenerationAnswer,
}

const TASKS_PER_THREAD: usize = 2;

struct ColumnStage<G: ColumnGenerator> {
    inputs: ColumnInputs<G>,
    drafts: Vec<ColumnDraft>,
    wanted: VecDeque<ColumnPos>,
    running: InFlight<ColumnPos, Task<()>>,
    answers: Vec<GenerationAnswer>,
}

impl<G: ColumnGenerator> ColumnStage<G> {
    fn take_back(&mut self, generated: GeneratedColumn) {
        self.drafts.push(generated.draft);
        self.answers.push(generated.answer);
    }

    fn has_room(&self) -> bool {
        AsyncComputeTaskPool::try_get().is_none_or(|pool| {
            self.running.len() < pool.thread_num().max(1).saturating_mul(TASKS_PER_THREAD)
        })
    }
}

impl<G: ColumnGenerator> Stage for ColumnStage<G> {
    const NAME: &'static str = "column generation";

    type Input = ColumnPos;
    type Output = GenerationAnswer;
    type TaskOutput = GeneratedColumn;

    fn receive(&mut self, column: ColumnPos) {
        self.wanted.push_back(column);
    }

    fn finish(&mut self, outcome: TaskOutcome<GeneratedColumn>) {
        let column = self.running.retire(outcome.id());
        match outcome {
            TaskOutcome::Finished { output, .. } => self.take_back(output),
            TaskOutcome::Dropped { .. } => {
                self.answers.extend(column.map(|column| GenerationAnswer {
                    column,
                    outcome: GenerationOutcome::Failed,
                }));
            }
        }
    }

    fn step(&mut self, step: &mut Step<'_, Self>) {
        while self.has_room()
            && let Some(column) = self.wanted.pop_front()
        {
            let draft = self
                .drafts
                .pop()
                .unwrap_or_else(|| ColumnDraft::new(self.inputs.tables.layout));
            let Some(pool) = AsyncComputeTaskPool::try_get() else {
                let generated = self.inputs.generate(column, draft);
                self.take_back(generated);
                continue;
            };
            let inputs = self.inputs.share();
            let end = step.begin_task();
            let id = end.id();
            let task = pool.spawn(async move { end.finish(inputs.generate(column, draft)) });
            self.running.push(id, column, task);
        }
        for answer in self.answers.drain(..) {
            step.emit(answer);
        }
    }

    fn has_work(&self) -> bool {
        (!self.wanted.is_empty() && self.has_room()) || !self.answers.is_empty()
    }

    fn is_idle(&self) -> bool {
        self.wanted.is_empty() && self.answers.is_empty() && self.running.is_empty()
    }
}

pub(crate) fn request_columns<G: ColumnGenerator>(
    mut generation: Query<(&mut ColumnDriver<G>, &mut ColumnRequests)>,
) {
    for (mut driver, mut requests) in &mut generation {
        for want in requests.take_wanted() {
            driver.link.send(want.column);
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
