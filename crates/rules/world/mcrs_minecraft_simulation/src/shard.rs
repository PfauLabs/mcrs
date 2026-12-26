use crate::chain::{Chain, ChainLimit};
use crate::{Message, PlaceWrite};
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_random_tick::{GameTick, PrecipitationHit, SequenceClock, ShardId};
use mcrs_minecraft_scheduled_tick::Kinds;
use mcrs_minecraft_simulation_queue::CollectScratch;
use mcrs_minecraft_simulation_queue::EventQueue;
use mcrs_minecraft_simulation_queue::{Collected, TickQueue};
use mcrs_minecraft_volume::PaletteBuffer;
use mcrs_voxel::BlockPos;
use rustc_hash::FxHashSet;

pub struct BlockShard<K: Kinds> {
    pub(crate) clock: SequenceClock,
    pub(crate) events: EventQueue<K::Block>,
    pub(crate) scratch: CollectScratch,
    pub(crate) collected_blocks: Vec<Collected<K::Block>>,
    pub(crate) collected_fluids: Vec<Collected<K::Fluid>>,
    pub(crate) ticking: FxHashSet<(BlockPos, K::Block)>,
    pub(crate) palette: PaletteBuffer,
    pub(crate) chain: Chain<K>,
    pub(crate) rain_hits: Vec<PrecipitationHit>,
    pub(crate) occupants: Vec<Aabb>,
    pub(crate) follow_ups: Vec<BlockPos>,
}

impl<K: Kinds> BlockShard<K> {
    pub fn new() -> Self {
        Self::default()
    }
}

impl<K: Kinds> Default for BlockShard<K> {
    fn default() -> Self {
        Self {
            clock: SequenceClock::new(),
            events: EventQueue::new(),
            scratch: CollectScratch::default(),
            collected_blocks: Vec::new(),
            collected_fluids: Vec::new(),
            ticking: FxHashSet::default(),
            palette: PaletteBuffer::default(),
            chain: Chain::default(),
            rain_hits: Vec::new(),
            follow_ups: Vec::new(),
            occupants: Vec::new(),
        }
    }
}

pub struct StepState<'a, K: Kinds> {
    pub shard: &'a mut BlockShard<K>,
    pub block_ticks: &'a mut TickQueue<K::Block>,
    pub fluid_ticks: &'a mut TickQueue<K::Fluid>,
}

impl<K: Kinds> StepState<'_, K> {
    pub(crate) fn reborrow(&mut self) -> StepState<'_, K> {
        StepState {
            shard: self.shard,
            block_ticks: self.block_ticks,
            fluid_ticks: self.fluid_ticks,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KernelConfig {
    pub tick_budget: u32,
    pub event_drain_bound: u32,
    pub chain_limit: ChainLimit,
}

impl Default for KernelConfig {
    fn default() -> Self {
        Self {
            tick_budget: 65_536,
            event_drain_bound: 1_000_000,
            chain_limit: ChainLimit::Limited(1_000_000),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Ingress,
    BlockTicks,
    FluidTicks,
    BlockEvents,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StepAt {
    pub now: GameTick,
    pub phase: Phase,
}

pub struct Env<'a, F, B, P> {
    pub partition: ShardId,
    pub facts: &'a F,
    pub behaviour: &'a B,
    pub policy: &'a P,
    pub config: &'a KernelConfig,
}

#[derive(Clone, Copy, Debug)]
pub struct PlaceInput<'a> {
    pub write: &'a PlaceWrite,
    pub limit: u16,
}

pub struct PhaseInput<'a, K: Kinds, O> {
    pub inbound: &'a [Message<K>],
    pub place: Option<PlaceInput<'a>>,
    pub bodies: &'a O,
}
