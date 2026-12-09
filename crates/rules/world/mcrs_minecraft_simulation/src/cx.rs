use crate::SimulationVolume;
use crate::access::{PartitionKind, SectionProperties};
use crate::behaviour::BlockFacts;
use crate::event_queue::{BlockEvent, QueuedEvent};
use crate::footprints::Footprints;
use crate::message::{ChainOrigin, Message, MessageBody};
use crate::output::StepOutput;
use crate::policy::{ChainOrder, OrderingPolicy};
use crate::region::Region;
use crate::scalar::{GameTick, ShardId};
use crate::sequence::{SubTick, TickKey};
use crate::shard::{BlockShard, Env, KernelConfig};
use crate::tick_queue::PositionedTick;
use mcrs_minecraft_scheduled_tick::{Kinds, TickUrgency};
use mcrs_minecraft_volume::{Access, Unavailable};
use mcrs_voxel::{BlockPos, BlockStateId, SectionPos};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Lane {
    Own,
    Away,
    Dropped,
}

fn tick_lane(kind: PartitionKind, access: Access, properties: SectionProperties) -> Lane {
    match (access, kind) {
        (Access::Write, PartitionKind::Shard)
            if properties.contains(SectionProperties::ACCEPTS_TICKS) =>
        {
            Lane::Own
        }
        (Access::Read | Access::Foreign, _) | (Access::Write, PartitionKind::Cell) => Lane::Away,
        _ => Lane::Dropped,
    }
}

fn event_lane(kind: PartitionKind, access: Access) -> Lane {
    match (access, kind) {
        (Access::Write | Access::Unloaded, PartitionKind::Shard) => Lane::Own,
        (Access::Read | Access::Foreign, _) | (Access::Write, PartitionKind::Cell) => Lane::Away,
        _ => Lane::Dropped,
    }
}

pub(crate) fn bump(counter: &mut u32) {
    *counter = counter.saturating_add(1);
}

fn due_after(now: GameTick, delay: i32) -> GameTick {
    GameTick(now.0.saturating_add(i64::from(delay)))
}

pub(crate) struct Cx<'a, K: Kinds, V, F, B> {
    pub(crate) shard: &'a mut BlockShard<K>,
    pub(crate) volume: &'a mut V,
    pub(crate) out: &'a mut StepOutput<K>,
    pub(crate) facts: &'a F,
    pub(crate) behaviour: &'a B,
    pub(crate) config: &'a KernelConfig,
    pub(crate) kind: PartitionKind,
    pub(crate) partition: ShardId,
    pub(crate) now: GameTick,
    pub(crate) chain_order: ChainOrder,
    pub(crate) task: Option<TileCx<'a, K>>,
}

pub(crate) struct TileCx<'a, K: Kinds> {
    pub(crate) region: Region,
    pub(crate) base: &'a BlockShard<K>,
    pub(crate) footprints: &'a Footprints,
    pub(crate) overflowed: bool,
}

impl<'a, K, V, F, B> Cx<'a, K, V, F, B>
where
    K: Kinds,
    V: SimulationVolume,
    F: BlockFacts<K>,
{
    pub(crate) fn new<P: OrderingPolicy>(
        shard: &'a mut BlockShard<K>,
        volume: &'a mut V,
        out: &'a mut StepOutput<K>,
        env: &Env<'a, F, B, P>,
        now: GameTick,
    ) -> Self {
        Self {
            shard,
            volume,
            out,
            facts: env.facts,
            behaviour: env.behaviour,
            config: env.config,
            kind: env.kind,
            partition: env.partition,
            now,
            chain_order: env.policy.chain_order(),
            task: None,
        }
    }

    pub(crate) fn fits(&mut self, at: BlockPos, state: BlockStateId) -> bool {
        let Some(task) = &mut self.task else {
            return true;
        };
        if !task.overflowed && task.region.fits(at, task.footprints.reach(state)) {
            return true;
        }
        task.overflowed = true;
        false
    }

    pub(crate) fn task_leaves(&mut self) -> bool {
        match &mut self.task {
            None => false,
            Some(task) => {
                task.overflowed = true;
                true
            }
        }
    }

    pub(crate) fn state(&mut self, pos: BlockPos) -> Result<BlockStateId, Unavailable> {
        match self.volume.block(pos) {
            Err(Unavailable::Outside) => Ok(self.facts.void_air()),
            Err(Unavailable::Foreign) => {
                if !self.task_leaves() {
                    bump(&mut self.out.report.foreign_reads);
                }
                Err(Unavailable::Foreign)
            }
            other => other,
        }
    }

    pub(crate) fn lane_for_tick(&self, pos: BlockPos) -> Lane {
        let section = SectionPos::from(pos);
        tick_lane(
            self.kind,
            self.volume.access(section),
            self.volume.properties(section),
        )
    }

    pub(crate) fn lane_for_event(&self, pos: BlockPos) -> Lane {
        event_lane(self.kind, self.volume.access(SectionPos::from(pos)))
    }

    pub(crate) fn origin_at(&self, stamp: SubTick) -> ChainOrigin {
        ChainOrigin {
            stamp,
            partition: self.partition,
        }
    }

    pub(crate) fn send(&mut self, stamp: SubTick, body: MessageBody<K>) {
        if !self.task_leaves() {
            self.defer(stamp, body);
        }
    }

    fn defer(&mut self, stamp: SubTick, body: MessageBody<K>) {
        let origin = self.origin_at(stamp);
        self.out.outbound.push(Message {
            stamp,
            origin,
            body,
        });
    }

    pub(crate) fn schedule_block_tick(
        &mut self,
        pos: BlockPos,
        block: K::Block,
        delay: i32,
        priority: TickUrgency,
    ) {
        let stamp = self.shard.clock.stamp(self.now);
        let due = due_after(self.now, delay);
        let body = MessageBody::BlockTick {
            pos,
            block,
            due,
            priority,
        };
        match self.lane_for_tick(pos) {
            Lane::Own if self.task.is_some() => self.defer(stamp, body),
            Lane::Own => self.push_block_tick(
                pos,
                block,
                TickKey {
                    due,
                    priority,
                    sequence: stamp,
                },
            ),
            Lane::Away => self.send(stamp, body),
            Lane::Dropped => bump(&mut self.out.report.unaccepted_ticks),
        }
    }

    pub(crate) fn schedule_fluid_tick(
        &mut self,
        pos: BlockPos,
        fluid: K::Fluid,
        delay: i32,
        priority: TickUrgency,
    ) {
        let stamp = self.shard.clock.stamp(self.now);
        let due = due_after(self.now, delay);
        let body = MessageBody::FluidTick {
            pos,
            fluid,
            due,
            priority,
        };
        match self.lane_for_tick(pos) {
            Lane::Own if self.task.is_some() => self.defer(stamp, body),
            Lane::Own => self.push_fluid_tick(
                pos,
                fluid,
                TickKey {
                    due,
                    priority,
                    sequence: stamp,
                },
            ),
            Lane::Away => self.send(stamp, body),
            Lane::Dropped => bump(&mut self.out.report.unaccepted_ticks),
        }
    }

    pub(crate) fn push_block_tick(&mut self, pos: BlockPos, kind: K::Block, key: TickKey) {
        self.shard
            .block_ticks
            .schedule(PositionedTick { pos, kind, key });
    }

    pub(crate) fn push_fluid_tick(&mut self, pos: BlockPos, kind: K::Fluid, key: TickKey) {
        self.shard
            .fluid_ticks
            .schedule(PositionedTick { pos, kind, key });
    }

    pub(crate) fn queue_block_event(&mut self, pos: BlockPos, block: K::Block, a: i32, b: i32) {
        let stamp = self.shard.clock.stamp(self.now);
        let event = BlockEvent { pos, block, a, b };
        match self.lane_for_event(pos) {
            Lane::Own if self.task.is_some() => self.defer(stamp, MessageBody::Event(event)),
            Lane::Own => self.push_event(stamp, event),
            Lane::Away => self.send(stamp, MessageBody::Event(event)),
            Lane::Dropped => bump(&mut self.out.report.unloaded_drops),
        }
    }

    pub(crate) fn push_event(&mut self, sequence: SubTick, event: BlockEvent<K::Block>) {
        self.shard.events.queue(QueuedEvent { sequence, event });
    }

    pub(crate) fn has_scheduled_block_tick(&mut self, pos: BlockPos, block: K::Block) -> bool {
        match self.lane_for_tick(pos) {
            Lane::Own => {}
            Lane::Away => {
                self.task_leaves();
                return false;
            }
            Lane::Dropped => return false,
        }
        let Some(task) = &self.task else {
            return self.shard.block_ticks.contains(pos, block);
        };
        task.base.block_ticks.contains(pos, block)
            || self.out.outbound.iter().any(|message| {
                matches!(message.body, MessageBody::BlockTick { pos: at, block: kind, .. }
                    if at == pos && kind == block)
            })
    }

    pub(crate) fn will_tick_this_tick(&self, pos: BlockPos, block: K::Block) -> bool {
        let shard = self.task.as_ref().map_or(&*self.shard, |task| task.base);
        shard.ticking.contains(&(pos, block))
    }
}
