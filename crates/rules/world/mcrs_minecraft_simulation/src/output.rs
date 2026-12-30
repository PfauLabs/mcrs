use crate::Message;
use mcrs_minecraft_block_behaviour::WriteRefusal;
use mcrs_minecraft_random_tick::BlockUpdateFlags;
use mcrs_minecraft_scheduled_tick::Kinds;
use mcrs_minecraft_simulation_queue::BlockEvent;
use mcrs_voxel::{BlockPos, BlockStateId, SectionPos};

pub(crate) const KEPT_POSITIONS: usize = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlockWrite {
    pub pos: BlockPos,
    pub old: BlockStateId,
    pub new: BlockStateId,
    pub flags: BlockUpdateFlags,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Destroyed {
    pub pos: BlockPos,
    pub state: BlockStateId,
    pub drops: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StartedFall {
    pub pos: BlockPos,
    pub state: BlockStateId,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BrokenPart {
    pub pos: BlockPos,
    pub state: BlockStateId,
    pub left: BlockStateId,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Broken {
    pub hit: BrokenPart,
    pub other: Option<BrokenPart>,
    pub hit_is_main: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StepReport {
    pub changed_writes: u32,
    pub first_refusal: Option<WriteRefusal>,
    pub unaccepted_ticks: u32,
    pub refused_sets: u32,
    pub unloaded_drops: u32,
    pub events_deferred: u32,
    pub events_left_by_bound: u32,
    pub foreign_reads: u32,
    pub first_chain_overflow: Option<BlockPos>,
    pub chain_overflows: u32,
    pub random_reruns: u32,
}

impl StepReport {
    pub(crate) fn absorb(&mut self, other: Self) {
        let Self {
            changed_writes,
            first_refusal,
            unaccepted_ticks,
            refused_sets,
            unloaded_drops,
            events_deferred,
            events_left_by_bound,
            foreign_reads,
            first_chain_overflow,
            chain_overflows,
            random_reruns,
        } = other;
        let add = |count: &mut u32, more: u32| *count = count.saturating_add(more);
        add(&mut self.changed_writes, changed_writes);
        self.first_refusal = self.first_refusal.or(first_refusal);
        add(&mut self.unaccepted_ticks, unaccepted_ticks);
        add(&mut self.refused_sets, refused_sets);
        add(&mut self.unloaded_drops, unloaded_drops);
        add(&mut self.events_deferred, events_deferred);
        add(&mut self.events_left_by_bound, events_left_by_bound);
        add(&mut self.foreign_reads, foreign_reads);
        add(&mut self.chain_overflows, chain_overflows);
        add(&mut self.random_reruns, random_reruns);
        self.first_chain_overflow = self.first_chain_overflow.or(first_chain_overflow);
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct OutputMark {
    pub(crate) writes: usize,
    outbound: usize,
    delivered: usize,
    destroyed: usize,
    falls: usize,
    report: StepReport,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StepOutput<K: Kinds> {
    pub writes: Vec<BlockWrite>,
    pub outbound: Vec<Message<K>>,
    pub delivered: Vec<BlockEvent<K::Block>>,
    pub destroyed: Vec<Destroyed>,
    pub falls: Vec<StartedFall>,
    pub broken: Option<Broken>,
    pub report: StepReport,
}

impl<K: Kinds> Default for StepOutput<K> {
    fn default() -> Self {
        Self {
            writes: Vec::new(),
            outbound: Vec::new(),
            delivered: Vec::new(),
            destroyed: Vec::new(),
            falls: Vec::new(),
            broken: None,
            report: StepReport::default(),
        }
    }
}

impl<K: Kinds> StepOutput<K> {
    pub fn clear(&mut self) {
        self.writes.clear();
        self.writes.shrink_to(KEPT_POSITIONS);
        self.outbound.clear();
        self.delivered.clear();
        self.destroyed.clear();
        self.falls.clear();
        self.broken = None;
        self.report = StepReport::default();
    }

    pub(crate) fn mark(&self) -> OutputMark {
        OutputMark {
            writes: self.writes.len(),
            outbound: self.outbound.len(),
            delivered: self.delivered.len(),
            destroyed: self.destroyed.len(),
            falls: self.falls.len(),
            report: self.report,
        }
    }

    pub(crate) fn truncate(&mut self, mark: OutputMark) {
        self.writes.truncate(mark.writes);
        self.outbound.truncate(mark.outbound);
        self.delivered.truncate(mark.delivered);
        self.destroyed.truncate(mark.destroyed);
        self.falls.truncate(mark.falls);
        self.report = mark.report;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum StepError {
    #[error("message for section {section} reached a partition that does not own it")]
    NotOwned { section: SectionPos },
}
