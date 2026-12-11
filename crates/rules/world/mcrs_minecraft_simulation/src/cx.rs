use crate::SimulationVolume;
use crate::access::{PartitionKind, SectionProperties};
use crate::chain::{Frame, has_direction_after, neighbour, next_direction};
use crate::message::{ChainOrigin, Message, MessageBody, UpdateRequest};
use crate::output::{BlockWrite, Destroyed, StepOutput};
use crate::region::Region;
use crate::shard::{BlockShard, Env, KernelConfig, StepState};
use mcrs_minecraft_block_behaviour::{
    BlockBehaviour, BlockFacts, StepBlocks, StepSchedule, StepUpdates, StepWrites,
};
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_random_tick::{
    BlockUpdateFlags, Footprints, GameTick, ShardId, SubTick, TickKey,
};
use mcrs_minecraft_scheduled_tick::{Kinds, TickUrgency};
use mcrs_minecraft_simulation_queue::{BlockEvent, QueuedEvent};
use mcrs_minecraft_simulation_queue::{ChainOrder, OrderingPolicy};
use mcrs_minecraft_simulation_queue::{PositionedTick, TickQueue};
use mcrs_minecraft_volume::{Access, SectionBlocks, Unavailable};
use mcrs_voxel::{BlockPos, BlockStateId, SectionPos};

use Direction::{Down, East, North, South, Up, West};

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
    pub(crate) block_ticks: &'a mut TickQueue<K::Block>,
    pub(crate) fluid_ticks: &'a mut TickQueue<K::Fluid>,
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
    pub(crate) base_block_ticks: &'a TickQueue<K::Block>,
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
        state: StepState<'a, K>,
        volume: &'a mut V,
        out: &'a mut StepOutput<K>,
        env: &Env<'a, F, B, P>,
        now: GameTick,
    ) -> Self {
        let StepState {
            shard,
            block_ticks,
            fluid_ticks,
        } = state;
        Self {
            shard,
            block_ticks,
            fluid_ticks,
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
        self.block_ticks.schedule(PositionedTick { pos, kind, key });
    }

    pub(crate) fn push_fluid_tick(&mut self, pos: BlockPos, kind: K::Fluid, key: TickKey) {
        self.fluid_ticks.schedule(PositionedTick { pos, kind, key });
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
            return self.block_ticks.contains(pos, block);
        };
        task.base_block_ticks.contains(pos, block)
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

impl<K, V, F, B> StepBlocks for Cx<'_, K, V, F, B>
where
    K: Kinds,
    V: SimulationVolume,
    F: BlockFacts<K>,
    B: BlockBehaviour<K>,
{
    fn state(&mut self, pos: BlockPos) -> Result<BlockStateId, Unavailable> {
        self.state(pos)
    }
}

impl<K, V, F, B> StepWrites for Cx<'_, K, V, F, B>
where
    K: Kinds,
    V: SimulationVolume,
    F: BlockFacts<K>,
    B: BlockBehaviour<K>,
{
    fn set(
        &mut self,
        pos: BlockPos,
        state: BlockStateId,
        flags: BlockUpdateFlags,
        limit: u16,
    ) -> bool {
        self.set(pos, state, flags, limit)
    }
}

impl<K, V, F, B> StepSchedule<K> for Cx<'_, K, V, F, B>
where
    K: Kinds,
    V: SimulationVolume,
    F: BlockFacts<K>,
    B: BlockBehaviour<K>,
{
    fn now(&self) -> GameTick {
        self.now
    }

    fn schedule_block_tick(
        &mut self,
        pos: BlockPos,
        block: K::Block,
        delay: i32,
        priority: TickUrgency,
    ) {
        self.schedule_block_tick(pos, block, delay, priority);
    }

    fn schedule_fluid_tick(
        &mut self,
        pos: BlockPos,
        fluid: K::Fluid,
        delay: i32,
        priority: TickUrgency,
    ) {
        self.schedule_fluid_tick(pos, fluid, delay, priority);
    }

    fn queue_block_event(&mut self, pos: BlockPos, block: K::Block, a: i32, b: i32) {
        self.queue_block_event(pos, block, a, b);
    }

    fn has_scheduled_block_tick(&mut self, pos: BlockPos, block: K::Block) -> bool {
        self.has_scheduled_block_tick(pos, block)
    }

    fn will_tick_this_tick(&self, pos: BlockPos, block: K::Block) -> bool {
        self.will_tick_this_tick(pos, block)
    }
}

impl<K, V, F, B> StepUpdates<K> for Cx<'_, K, V, F, B>
where
    K: Kinds,
    V: SimulationVolume,
    F: BlockFacts<K>,
    B: BlockBehaviour<K>,
{
    fn update_neighbours(&mut self, pos: BlockPos, source: K::Block, skip: Option<Direction>) {
        self.offer(UpdateRequest::Around {
            source: pos,
            block: source,
            skip,
        });
    }

    fn update_neighbour(&mut self, target: BlockPos, source: K::Block) {
        self.offer(UpdateRequest::Single {
            target,
            block: source,
        });
    }

    fn update_neighbour_with_state(
        &mut self,
        target: BlockPos,
        state: BlockStateId,
        source: K::Block,
        moved_by_piston: bool,
    ) {
        self.offer(UpdateRequest::WithState {
            target,
            state,
            block: source,
            moved_by_piston,
        });
    }
}

impl<K, V, F, B> Cx<'_, K, V, F, B>
where
    K: Kinds,
    V: SimulationVolume,
    F: BlockFacts<K>,
    B: BlockBehaviour<K>,
{
    pub(crate) fn set(
        &mut self,
        pos: BlockPos,
        state: BlockStateId,
        flags: BlockUpdateFlags,
        limit: u16,
    ) -> bool {
        if self.task.as_ref().is_some_and(|task| task.overflowed) {
            return false;
        }
        match self.volume.access(SectionPos::from(pos)) {
            Access::Write => self.write_block(pos, state, flags, limit),
            Access::Read | Access::Foreign => {
                let stamp = self.shard.clock.stamp(self.now);
                self.send(
                    stamp,
                    MessageBody::Set {
                        pos,
                        state,
                        flags,
                        limit,
                    },
                );
                false
            }
            Access::Unloaded | Access::Outside => {
                bump(&mut self.out.report.refused_sets);
                false
            }
        }
    }

    fn section_is_air(&mut self, pos: BlockPos) -> bool {
        let facts = self.facts;
        let Ok(section) = self.volume.section(SectionPos::from(pos)) else {
            return false;
        };
        section
            .palette(&mut self.shard.palette)
            .iter()
            .all(|(state, _)| facts.is_air(state))
    }

    fn holds_block_of(&self, pos: BlockPos, state: BlockStateId) -> bool {
        self.volume
            .block(pos)
            .is_ok_and(|now| self.facts.block_of(now) == self.facts.block_of(state))
    }

    fn write_block(
        &mut self,
        pos: BlockPos,
        state: BlockStateId,
        flags: BlockUpdateFlags,
        limit: u16,
    ) -> bool {
        if self.facts.is_air(state) && self.section_is_air(pos) {
            return false;
        }
        let Ok(old) = self.volume.set_block(pos, state) else {
            return false;
        };
        if old == state {
            return false;
        }
        self.out.writes.push(BlockWrite {
            pos,
            old,
            new: state,
            flags,
        });
        let behaviour = self.behaviour;
        let moved_by_piston = flags.contains(BlockUpdateFlags::MOVE_BY_PISTON);
        let type_changed = self.facts.block_of(old) != self.facts.block_of(state);
        let removal =
            flags.intersects(BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::MOVE_BY_PISTON);
        if (type_changed || self.facts.is_rail(state)) && removal && self.fits(pos, old) {
            behaviour.removed(self, pos, old, moved_by_piston);
        }
        if !self.holds_block_of(pos, state) {
            return false;
        }
        if !flags.contains(BlockUpdateFlags::SKIP_ON_PLACE) && self.fits(pos, state) {
            behaviour.placed(self, pos, state, old, moved_by_piston);
        }
        if self.volume.block(pos).is_ok_and(|now| now == state) {
            if flags.contains(BlockUpdateFlags::NEIGHBORS) {
                self.update_neighbours(pos, self.facts.block_of(old), None);
                if self.facts.has_analog_output(state) {
                    self.update_comparators(pos, self.facts.block_of(state));
                }
            }
            if !flags.contains(BlockUpdateFlags::KNOWN_SHAPE) {
                self.emit_indirect_shape_updates(pos, old, flags, limit);
                self.emit_shape_updates(pos, state, flags, limit);
                self.emit_indirect_shape_updates(pos, state, flags, limit);
            }
        }
        true
    }

    pub(crate) fn destroy(&mut self, pos: BlockPos, drops: bool, limit: u16) -> bool {
        let Ok(old) = self.state(pos) else {
            return false;
        };
        if self.facts.is_air(old) {
            return false;
        }
        self.out.destroyed.push(Destroyed {
            pos,
            state: old,
            drops,
        });
        let replacement = self.facts.legacy_block_of_fluid(old);
        self.set(
            pos,
            replacement,
            BlockUpdateFlags::from_bits_retain(3),
            limit,
        )
    }

    pub(crate) fn emit_shape_updates(
        &mut self,
        pos: BlockPos,
        state: BlockStateId,
        flags: BlockUpdateFlags,
        limit: u16,
    ) {
        let Some(limit) = limit.checked_sub(1) else {
            return;
        };
        let flags =
            flags.difference(BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::SUPPRESS_DROPS);
        for direction in self.chain_order.shapes {
            if let Some(target) = neighbour(pos, direction) {
                self.offer(UpdateRequest::Shape {
                    target,
                    from: direction.opposite(),
                    neighbour_state: state,
                    flags,
                    limit,
                });
            }
        }
    }

    pub(crate) fn emit_indirect_shape_updates(
        &mut self,
        pos: BlockPos,
        state: BlockStateId,
        flags: BlockUpdateFlags,
        limit: u16,
    ) {
        let Some(limit) = limit.checked_sub(1) else {
            return;
        };
        let flags =
            flags.difference(BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::SUPPRESS_DROPS);
        let facts = self.facts;
        if !facts.is_redstone_wire(state) {
            return;
        }
        for direction in [North, East, South, West] {
            if !facts.wire_connects(state, direction) {
                continue;
            }
            let Some(adjacent) = neighbour(pos, direction) else {
                continue;
            };
            if self
                .state(adjacent)
                .is_ok_and(|state| facts.is_redstone_wire(state))
            {
                continue;
            }
            for vertical in [Down, Up] {
                let Some(target) = neighbour(adjacent, vertical) else {
                    continue;
                };
                if !self
                    .state(target)
                    .is_ok_and(|state| facts.is_redstone_wire(state))
                {
                    continue;
                }
                let Some(neighbour_pos) = neighbour(pos, vertical) else {
                    continue;
                };
                let Ok(neighbour_state) = self.state(neighbour_pos) else {
                    continue;
                };
                self.offer(UpdateRequest::Shape {
                    target,
                    from: direction.opposite(),
                    neighbour_state,
                    flags,
                    limit,
                });
            }
        }
    }

    pub(crate) fn update_comparators(&mut self, pos: BlockPos, source: K::Block) {
        let facts = self.facts;
        for direction in [North, East, South, West] {
            let Some(target) = neighbour(pos, direction) else {
                continue;
            };
            if !matches!(
                self.volume.access(SectionPos::from(target)),
                Access::Read | Access::Write
            ) {
                continue;
            }
            let Ok(state) = self.state(target) else {
                continue;
            };
            if facts.is_comparator(state) {
                self.update_neighbour_with_state(target, state, source, false);
                continue;
            }
            if !facts.is_redstone_conductor(state) {
                continue;
            }
            let Some(far) = neighbour(target, direction) else {
                continue;
            };
            let Ok(far_state) = self.state(far) else {
                continue;
            };
            if facts.is_comparator(far_state) {
                self.update_neighbour_with_state(far, far_state, source, false);
            }
        }
    }

    pub(crate) fn offer(&mut self, request: UpdateRequest<K>) {
        let chain = &mut self.shard.chain;
        let outermost = chain.enter();
        let accepted =
            chain.count_offer(self.config.chain_limit, request.pos(), &mut self.out.report);
        if accepted {
            self.admit(request);
        }
        if outermost {
            self.drain_chain();
            self.shard.chain.end(&mut self.out.chains);
        }
    }

    pub(crate) fn seed_chain(
        &mut self,
        origin: ChainOrigin,
        offered: u32,
        run: &[Message<K>],
    ) -> u32 {
        self.shard.chain.seed(origin, offered);
        for message in run {
            self.shard.clock.observe(message.stamp);
            if let MessageBody::Update(request) = message.body {
                self.admit(request);
            }
        }
        self.drain_chain();
        let ended = self.shard.chain.count();
        self.shard.chain.end(&mut self.out.chains);
        ended
    }

    fn admit(&mut self, request: UpdateRequest<K>) {
        let access = self.volume.access(SectionPos::from(request.pos()));
        match (access, request) {
            (Access::Write, _)
            | (Access::Unloaded | Access::Outside, UpdateRequest::Around { .. }) => {
                self.shard.chain.add(request);
            }
            (Access::Read | Access::Foreign, _) => self.send_update(request),
            (Access::Unloaded, _) => bump(&mut self.out.report.unloaded_drops),
            (Access::Outside, _) => {}
        }
    }

    fn send_update(&mut self, request: UpdateRequest<K>) {
        if self.task_leaves() {
            return;
        }
        let stamp = self.shard.clock.stamp(self.now);
        let own = self.origin_at(stamp);
        let origin = self.shard.chain.sent_from(own);
        self.out.outbound.push(Message {
            stamp,
            origin,
            body: MessageBody::Update(request),
        });
    }

    fn drain_chain(&mut self) {
        while let Some(mut frame) = self.shard.chain.next_frame() {
            if self.run_step(&mut frame) {
                self.shard.chain.resume(frame);
            }
        }
    }

    fn run_step(&mut self, frame: &mut Frame<K>) -> bool {
        match frame.request {
            UpdateRequest::Around {
                source,
                block,
                skip,
            } => {
                let order = self.chain_order.neighbours;
                let Some((direction, next)) = next_direction(&order, skip, frame.next) else {
                    return false;
                };
                frame.next = next;
                self.run_around(source, block, direction);
                has_direction_after(&order, skip, next)
            }
            UpdateRequest::Single { target, block } => {
                self.run_single(target, block);
                false
            }
            UpdateRequest::WithState {
                target,
                state,
                block,
                moved_by_piston,
            } => {
                let behaviour = self.behaviour;
                if self.fits(target, state) {
                    behaviour.neighbour_changed(self, target, state, block, moved_by_piston);
                }
                false
            }
            UpdateRequest::Shape {
                target,
                from,
                neighbour_state,
                flags,
                limit,
            } => {
                self.run_shape(target, from, neighbour_state, flags, limit);
                false
            }
        }
    }

    fn run_around(&mut self, source: BlockPos, block: K::Block, direction: Direction) {
        let Some(target) = neighbour(source, direction) else {
            return;
        };
        match self.volume.access(SectionPos::from(target)) {
            Access::Write => self.run_single(target, block),
            Access::Read | Access::Foreign => {
                self.send_update(UpdateRequest::Single { target, block });
            }
            Access::Unloaded => bump(&mut self.out.report.unloaded_drops),
            Access::Outside => {}
        }
    }

    fn run_single(&mut self, target: BlockPos, block: K::Block) {
        let behaviour = self.behaviour;
        if let Ok(state) = self.state(target)
            && self.fits(target, state)
        {
            behaviour.neighbour_changed(self, target, state, block, false);
        }
    }

    fn run_shape(
        &mut self,
        target: BlockPos,
        from: Direction,
        neighbour_state: BlockStateId,
        flags: BlockUpdateFlags,
        limit: u16,
    ) {
        let Ok(current) = self.state(target) else {
            return;
        };
        if flags.contains(BlockUpdateFlags::SKIP_SHAPE_UPDATE_ON_WIRE)
            && self.facts.is_redstone_wire(current)
        {
            return;
        }
        let Some(changed) = neighbour(target, from) else {
            return;
        };
        if !self.fits(target, current) {
            return;
        }
        let behaviour = self.behaviour;
        let next = behaviour.update_shape(self, target, current, from, changed, neighbour_state);
        if next == current {
            return;
        }
        if self.facts.is_air(next) {
            self.destroy(
                target,
                !flags.contains(BlockUpdateFlags::SUPPRESS_DROPS),
                limit,
            );
        } else {
            self.set(
                target,
                next,
                flags.difference(BlockUpdateFlags::SUPPRESS_DROPS),
                limit,
            );
        }
    }
}
