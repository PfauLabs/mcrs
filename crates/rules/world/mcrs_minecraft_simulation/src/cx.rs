use crate::SimulationVolume;
use crate::access::SectionProperties;
use crate::chain::{Frame, has_direction_after, neighbour, next_direction};
use crate::message::{Message, MessageBody, PlaceWrite, UpdateRequest};
use crate::output::WriteOutcome;
use crate::output::{BlockWrite, Destroyed, StepOutput};
use crate::region::Region;
use crate::shard::{BlockShard, Env, KernelConfig, StepState};
use core::mem;
use mcrs_minecraft_block_behaviour::{
    BlockBehaviour, BlockFacts, Movement, StepBlocks, StepSchedule, StepUpdates, StepWrites,
    WriteId, WriteIdRange, WriteKind, WriteRefusal, WriteResult,
};
use mcrs_minecraft_collision_query::BodyView;
use mcrs_minecraft_collision_shape::Aabb as BodyBox;
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_random_tick::{BlockUpdateFlags, Footprints, GameTick, SubTick, TickKey};
use mcrs_minecraft_scheduled_tick::{Kinds, TickUrgency};
use mcrs_minecraft_simulation_queue::{BlockEvent, QueuedEvent};
use mcrs_minecraft_simulation_queue::{ChainOrder, OrderingPolicy};
use mcrs_minecraft_simulation_queue::{PositionedTick, TickQueue};
use mcrs_minecraft_volume::{Access, Denied, SectionBlocks, Unavailable};
use mcrs_minecraft_voxel_shape::Aabb as ShapeBox;
use mcrs_voxel::{BlockPos, BlockStateId, LocalPos, SectionPos};

use Direction::{Down, East, North, South, Up, West};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Lane {
    Own,
    Away,
    Dropped,
}

fn tick_lane(access: Access, properties: SectionProperties) -> Lane {
    match access {
        Access::Write if properties.contains(SectionProperties::ACCEPTS_TICKS) => Lane::Own,
        Access::Read | Access::Foreign => Lane::Away,
        _ => Lane::Dropped,
    }
}

fn event_lane(access: Access) -> Lane {
    match access {
        Access::Write | Access::Unloaded => Lane::Own,
        Access::Read | Access::Foreign => Lane::Away,
        Access::Outside => Lane::Dropped,
    }
}

#[derive(Clone, Copy)]
pub(crate) enum SetOutcome {
    Written { state: BlockStateId, changed: bool },
    Sent,
    Refused(WriteRefusal),
    Skipped,
}

impl SetOutcome {
    pub(crate) fn changed(self) -> bool {
        matches!(self, Self::Written { changed: true, .. })
    }

    fn into_result(self) -> WriteResult {
        match self {
            Self::Written { state, changed } => WriteResult::Written { state, changed },
            Self::Refused(refusal) => WriteResult::Refused(refusal),
            Self::Sent | Self::Skipped => WriteResult::Refused(WriteRefusal::NotWritable),
        }
    }
}

fn set_message<K: Kinds>(
    pos: BlockPos,
    state: BlockStateId,
    flags: BlockUpdateFlags,
    limit: u16,
) -> MessageBody<K> {
    MessageBody::Set {
        id: None,
        kind: WriteKind::Set,
        pos,
        state,
        flags,
        limit,
    }
}

pub(crate) fn bump(counter: &mut u32) {
    *counter = counter.saturating_add(1);
}

fn due_after(now: GameTick, delay: i32) -> GameTick {
    GameTick(now.0.saturating_add(i64::from(delay)))
}

pub(crate) struct Cx<'a, K: Kinds, V, F, B, O> {
    pub(crate) shard: &'a mut BlockShard<K>,
    pub(crate) block_ticks: &'a mut TickQueue<K::Block>,
    pub(crate) fluid_ticks: &'a mut TickQueue<K::Fluid>,
    pub(crate) volume: &'a mut V,
    pub(crate) out: &'a mut StepOutput<K>,
    pub(crate) facts: &'a F,
    pub(crate) behaviour: &'a B,
    pub(crate) bodies: &'a O,
    pub(crate) config: &'a KernelConfig,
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

impl<'a, K, V, F, B, O> Cx<'a, K, V, F, B, O>
where
    K: Kinds,
    V: SimulationVolume,
    F: BlockFacts<K>,
{
    pub(crate) fn new<P: OrderingPolicy>(
        state: StepState<'a, K>,
        volume: &'a mut V,
        out: &'a mut StepOutput<K>,
        env: &Env<'a, F, B, P, O>,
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
            bodies: env.bodies,
            config: env.config,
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
        tick_lane(self.volume.access(section), self.volume.properties(section))
    }

    pub(crate) fn lane_for_event(&self, pos: BlockPos) -> Lane {
        event_lane(self.volume.access(SectionPos::from(pos)))
    }

    pub(crate) fn send(&mut self, stamp: SubTick, body: MessageBody<K>) {
        if !self.task_leaves() {
            self.defer(stamp, body);
        }
    }

    fn defer(&mut self, stamp: SubTick, body: MessageBody<K>) {
        self.out.outbound.push(Message { stamp, body });
    }

    fn schedule_tick(
        &mut self,
        pos: BlockPos,
        delay: i32,
        priority: TickUrgency,
        message: impl FnOnce(GameTick) -> MessageBody<K>,
        push: impl FnOnce(&mut Self, TickKey),
    ) {
        let stamp = self.shard.clock.stamp(self.now);
        let due = due_after(self.now, delay);
        match self.lane_for_tick(pos) {
            Lane::Own if self.task.is_some() => self.defer(stamp, message(due)),
            Lane::Own => push(
                self,
                TickKey {
                    due,
                    priority,
                    sequence: stamp,
                },
            ),
            Lane::Away => self.send(stamp, message(due)),
            Lane::Dropped => bump(&mut self.out.report.unaccepted_ticks),
        }
    }

    pub(crate) fn schedule_block_tick(
        &mut self,
        pos: BlockPos,
        block: K::Block,
        delay: i32,
        priority: TickUrgency,
    ) {
        self.schedule_tick(
            pos,
            delay,
            priority,
            |due| MessageBody::BlockTick {
                pos,
                block,
                due,
                priority,
            },
            |cx, key| cx.push_block_tick(pos, block, key),
        );
    }

    pub(crate) fn schedule_fluid_tick(
        &mut self,
        pos: BlockPos,
        fluid: K::Fluid,
        delay: i32,
        priority: TickUrgency,
    ) {
        self.schedule_tick(
            pos,
            delay,
            priority,
            |due| MessageBody::FluidTick {
                pos,
                fluid,
                due,
                priority,
            },
            |cx, key| cx.push_fluid_tick(pos, fluid, key),
        );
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

impl<K, V, F, B, O> StepBlocks for Cx<'_, K, V, F, B, O>
where
    K: Kinds,
    V: SimulationVolume,
    F: BlockFacts<K>,
    B: BlockBehaviour<K>,
    O: BodyView,
{
    fn state(&mut self, pos: BlockPos) -> Result<BlockStateId, Unavailable> {
        self.state(pos)
    }
}

impl<K, V, F, B, O> StepWrites for Cx<'_, K, V, F, B, O>
where
    K: Kinds,
    V: SimulationVolume,
    F: BlockFacts<K>,
    B: BlockBehaviour<K>,
    O: BodyView,
{
    fn set(
        &mut self,
        pos: BlockPos,
        state: BlockStateId,
        flags: BlockUpdateFlags,
        limit: u16,
    ) -> bool {
        self.set(pos, state, flags, limit).changed()
    }
}

impl<K, V, F, B, O> StepSchedule<K> for Cx<'_, K, V, F, B, O>
where
    K: Kinds,
    V: SimulationVolume,
    F: BlockFacts<K>,
    B: BlockBehaviour<K>,
    O: BodyView,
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

impl<K, V, F, B, O> StepUpdates<K> for Cx<'_, K, V, F, B, O>
where
    K: Kinds,
    V: SimulationVolume,
    F: BlockFacts<K>,
    B: BlockBehaviour<K>,
    O: BodyView,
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
        movement: Movement,
    ) {
        self.offer(UpdateRequest::WithState {
            target,
            state,
            block: source,
            movement,
        });
    }
}

impl<K, V, F, B, O> Cx<'_, K, V, F, B, O>
where
    K: Kinds,
    V: SimulationVolume,
    F: BlockFacts<K>,
    B: BlockBehaviour<K>,
    O: BodyView,
{
    pub(crate) fn set(
        &mut self,
        pos: BlockPos,
        state: BlockStateId,
        flags: BlockUpdateFlags,
        limit: u16,
    ) -> SetOutcome {
        if self.task.as_ref().is_some_and(|task| task.overflowed) {
            return SetOutcome::Skipped;
        }
        match self.volume.access(SectionPos::from(pos)).check_write() {
            Ok(()) => self.write_block(pos, state, flags, limit),
            Err(denied) => self.deny(denied, set_message(pos, state, flags, limit)),
        }
    }

    fn deny(&mut self, denied: Denied, message: MessageBody<K>) -> SetOutcome {
        let refusal = match denied {
            Denied::ReadOnly | Denied::Foreign => {
                let stamp = self.shard.clock.stamp(self.now);
                self.send(stamp, message);
                return SetOutcome::Sent;
            }
            Denied::Unloaded => WriteRefusal::Unloaded,
            Denied::Outside => WriteRefusal::OutsideWorld,
        };
        bump(&mut self.out.report.refused_sets);
        SetOutcome::Refused(refusal)
    }

    pub(crate) fn write(
        &mut self,
        id: Option<WriteId>,
        kind: WriteKind,
        pos: BlockPos,
        state: BlockStateId,
        flags: BlockUpdateFlags,
        limit: u16,
    ) {
        let body = MessageBody::Set {
            id,
            kind,
            pos,
            state,
            flags,
            limit,
        };
        if self.task.is_some() && !matches!(kind, WriteKind::Set) {
            let stamp = self.shard.clock.stamp(self.now);
            self.defer(stamp, body);
            return;
        }
        if let WriteKind::FollowUp { range } = kind {
            let positions = self.run_follow_ups(Some(range));
            if let Some(id) = id {
                self.out.outcomes.push(WriteOutcome {
                    id,
                    pos,
                    result: WriteResult::Updated { positions },
                });
            }
            return;
        }
        let result = match self.volume.access(SectionPos::from(pos)) {
            Access::Write => self.resolve_and_write(id, kind, pos, state, flags, limit),
            Access::Read | Access::Foreign => {
                let stamp = self.shard.clock.stamp(self.now);
                self.send(stamp, body);
                return;
            }
            Access::Unloaded => WriteResult::Refused(WriteRefusal::Unloaded),
            Access::Outside => WriteResult::Refused(WriteRefusal::OutsideWorld),
        };
        if matches!(result, WriteResult::Refused(_)) {
            bump(&mut self.out.report.refused_sets);
        }
        if let Some(id) = id {
            self.out.outcomes.push(WriteOutcome { id, pos, result });
        }
    }

    fn resolve_and_write(
        &mut self,
        id: Option<WriteId>,
        kind: WriteKind,
        pos: BlockPos,
        state: BlockStateId,
        flags: BlockUpdateFlags,
        limit: u16,
    ) -> WriteResult {
        let behaviour = self.behaviour;
        let resolved = match kind {
            WriteKind::Set | WriteKind::FollowUp { .. } => Ok(state),
            WriteKind::Adapt { listed } => behaviour
                .adapt_state(state, pos, listed, |at| match self.state(at) {
                    Err(Unavailable::Unloaded) => Ok(BlockStateId::AIR),
                    read => read,
                })
                .map_err(|_| WriteRefusal::Unloaded),
        };
        match resolved {
            Ok(state) => {
                let outcome = self.set(pos, state, flags, limit);
                if outcome.changed() && matches!(kind, WriteKind::Adapt { .. }) {
                    self.shard.follow_ups.push((id, pos));
                }
                outcome.into_result()
            }
            Err(refusal) => WriteResult::Refused(refusal),
        }
    }

    pub(crate) fn run_follow_ups(&mut self, range: Option<WriteIdRange>) -> u32 {
        let mut pending = mem::take(&mut self.shard.follow_ups);
        let mut ran: u32 = 0;
        pending.retain(|&(id, pos)| {
            let selected = range.is_none_or(|range| id.is_some_and(|id| range.contains(id)));
            if !selected {
                return true;
            }
            ran = ran.saturating_add(1);
            let Ok(state) = self.state(pos) else {
                return false;
            };
            let block = self.facts.block_of(state);
            self.update_neighbours(pos, block, None);
            if self.facts.has_analog_output(state) {
                self.update_comparators(pos, block);
            }
            false
        });
        pending.append(&mut self.shard.follow_ups);
        self.shard.follow_ups = pending;
        ran
    }

    pub(crate) fn place(
        &mut self,
        id: WriteId,
        clicked: BlockPos,
        limit: u16,
        write: Option<&PlaceWrite>,
    ) {
        let (pos, result) = match write {
            Some(write) => self.resolve_place(clicked, limit, write),
            None => (clicked, WriteResult::Refused(WriteRefusal::NotPlaceable)),
        };
        if matches!(result, WriteResult::Refused(_)) {
            bump(&mut self.out.report.refused_placements);
        }
        self.out.outcomes.push(WriteOutcome { id, pos, result });
    }

    fn resolve_place(
        &mut self,
        clicked: BlockPos,
        limit: u16,
        write: &PlaceWrite,
    ) -> (BlockPos, WriteResult) {
        let behaviour = self.behaviour;
        let placement = match behaviour.place(&write.request, |at| self.state(at)) {
            Ok(placement) => placement,
            Err(refusal) => return (clicked, WriteResult::Refused(refusal)),
        };
        let target = placement.target;
        let refusal = match self.volume.access(SectionPos::from(target)) {
            Access::Write if self.obstructed(target, placement.state, write) => {
                Some(WriteRefusal::Obstructed)
            }
            Access::Write => None,
            Access::Outside => Some(WriteRefusal::OutsideWorld),
            Access::Read | Access::Foreign => Some(WriteRefusal::NotWritable),
            Access::Unloaded => Some(WriteRefusal::Unloaded),
        };
        let result = if let Some(refusal) = refusal {
            WriteResult::Refused(refusal)
        } else {
            self.set(target, placement.state, BlockUpdateFlags::ALL, limit)
                .into_result()
        };
        (target, result)
    }

    fn obstructed(&mut self, pos: BlockPos, state: BlockStateId, write: &PlaceWrite) -> bool {
        let shape = self.facts.collision_boxes(state);
        let origin = pos.as_dvec3();
        let placed = |bounds: &ShapeBox| {
            BodyBox::new(bounds.min.as_dvec3(), bounds.max.as_dvec3()).translate(origin)
        };
        let Some(reach) = shape
            .iter()
            .map(placed)
            .reduce(|all, bounds| BodyBox::new(all.min.min(bounds.min), all.max.max(bounds.max)))
        else {
            return false;
        };
        let occupants = &mut self.shard.occupants;
        occupants.clear();
        if write.bounds.intersects(&reach) {
            occupants.push(write.bounds);
        }
        self.bodies.occupants(reach, write.placer, occupants);
        let obstructed = occupants.iter().any(|body| {
            shape
                .iter()
                .map(placed)
                .any(|bounds| bounds.intersects(body))
        });
        occupants.clear();
        obstructed
    }

    fn held_air(&mut self, pos: BlockPos) -> Option<BlockStateId> {
        let facts = self.facts;
        let Ok(section) = self.volume.section(SectionPos::from(pos)) else {
            return None;
        };
        section
            .palette(&mut self.shard.palette)
            .iter()
            .all(|(state, _)| facts.is_air(state))
            .then(|| section.get(LocalPos::from(pos)))
    }

    fn stored_after(&self, written: usize, pos: BlockPos, state: BlockStateId) -> BlockStateId {
        self.out
            .writes
            .iter()
            .skip(written)
            .rev()
            .find(|write| write.pos == pos)
            .map_or(state, |write| write.new)
    }

    fn write_block(
        &mut self,
        pos: BlockPos,
        state: BlockStateId,
        flags: BlockUpdateFlags,
        limit: u16,
    ) -> SetOutcome {
        if self.facts.is_air(state)
            && let Some(held) = self.held_air(pos)
        {
            return SetOutcome::Written {
                state: held,
                changed: false,
            };
        }
        let old = match self.volume.set_block(pos, state) {
            Ok(old) => old,
            Err(denied) => return self.deny(denied, set_message(pos, state, flags, limit)),
        };
        if old == state {
            return SetOutcome::Written {
                state,
                changed: false,
            };
        }
        self.out.writes.push(BlockWrite {
            pos,
            old,
            new: state,
            flags,
        });
        let written = self.out.writes.len();
        let behaviour = self.behaviour;
        let moved_by_piston = flags.contains(BlockUpdateFlags::MOVE_BY_PISTON);
        let type_changed = self.facts.block_of(old) != self.facts.block_of(state);
        let removal =
            flags.intersects(BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::MOVE_BY_PISTON);
        if (type_changed || self.facts.is_rail(state)) && removal && self.fits(pos, old) {
            behaviour.removed(self, pos, old, moved_by_piston);
        }
        let held = self.stored_after(written, pos, state);
        if self.facts.block_of(held) != self.facts.block_of(state) {
            return SetOutcome::Written {
                state: held,
                changed: false,
            };
        }
        if !flags.contains(BlockUpdateFlags::SKIP_ON_PLACE) && self.fits(pos, state) {
            behaviour.placed(self, pos, state, old, moved_by_piston);
        }
        if self.stored_after(written, pos, state) == state {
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
        SetOutcome::Written {
            state: self.stored_after(written, pos, state),
            changed: true,
        }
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
        .changed()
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
                self.update_neighbour_with_state(target, state, source, Movement::InPlace);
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
                self.update_neighbour_with_state(far, far_state, source, Movement::InPlace);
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
            self.shard.chain.end();
        }
    }

    pub(crate) fn seed_chain(&mut self, run: &[Message<K>]) {
        self.shard.chain.seed();
        for message in run {
            self.shard.clock.observe(message.stamp);
            if let MessageBody::Update(request) = message.body {
                self.admit(request);
            }
        }
        self.drain_chain();
        self.shard.chain.end();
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
        self.out.outbound.push(Message {
            stamp,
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
                movement,
            } => {
                let behaviour = self.behaviour;
                if self.fits(target, state) {
                    behaviour.neighbour_changed(self, target, state, block, movement);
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
            behaviour.neighbour_changed(self, target, state, block, Movement::InPlace);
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
