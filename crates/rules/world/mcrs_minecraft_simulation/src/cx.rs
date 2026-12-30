use crate::SimulationVolume;
use crate::access::SectionProperties;
use crate::chain::{Frame, has_direction_after, neighbour, next_direction};
use crate::message::{CellWrite, Message, MessageBody, PlaceWrite, UpdateRequest};
use crate::output::{
    BlockWrite, Broken, BrokenPart, Destroyed, KEPT_POSITIONS, StartedFall, StepOutput,
};
use crate::region::Region;
use crate::shard::{BlockShard, BreakInput, KernelConfig, PlaceInput};
use core::mem;
use mcrs_minecraft_block_behaviour::{
    BlockBehaviour, BlockFacts, FactFlags, Movement, StepBlocks, StepSchedule, StepUpdates,
    StepWrites, WriteKind, WriteRefusal,
};
use mcrs_minecraft_collision_query::Occupants;
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_random_tick::{BlockUpdateFlags, Footprints, GameTick, SubTick, TickKey};
use mcrs_minecraft_scheduled_tick::{Kinds, TickUrgency};
use mcrs_minecraft_simulation_queue::ChainOrder;
use mcrs_minecraft_simulation_queue::{BlockEvent, QueuedEvent};
use mcrs_minecraft_simulation_queue::{PositionedTick, TickQueue};
use mcrs_minecraft_volume::{Access, SectionBlocks, Unavailable};
use mcrs_minecraft_voxel_shape::Aabb as ShapeBox;
use mcrs_voxel::{BlockPos, BlockStateId, SectionPos};

use Direction::{Down, East, North, South, Up, West};

const CASCADE_LIMIT: u16 = 512;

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

pub(crate) fn bump(counter: &mut u32) {
    *counter = counter.saturating_add(1);
}

fn due_after(now: GameTick, delay: i32) -> GameTick {
    GameTick(now.0.saturating_add(i64::from(delay)))
}

pub(crate) struct Cx<'a, K: Kinds, V, B> {
    pub(crate) shard: &'a mut BlockShard<K>,
    pub(crate) block_ticks: &'a mut TickQueue<K::Block>,
    pub(crate) fluid_ticks: &'a mut TickQueue<K::Fluid>,
    pub(crate) volume: &'a mut V,
    pub(crate) out: &'a mut StepOutput<K>,
    pub(crate) facts: &'a BlockFacts<K>,
    pub(crate) behaviour: &'a B,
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

impl<K, V, B> Cx<'_, K, V, B>
where
    K: Kinds,
    V: SimulationVolume,
{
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

impl<K, V, B> StepBlocks for Cx<'_, K, V, B>
where
    K: Kinds,
    V: SimulationVolume,
    B: BlockBehaviour<K>,
{
    fn state(&mut self, pos: BlockPos) -> Result<BlockStateId, Unavailable> {
        self.state(pos)
    }
}

impl<K, V, B> StepWrites for Cx<'_, K, V, B>
where
    K: Kinds,
    V: SimulationVolume,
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

    fn start_fall(&mut self, pos: BlockPos, state: BlockStateId) {
        self.out.falls.push(StartedFall { pos, state });
    }
}

impl<K, V, B> StepSchedule<K> for Cx<'_, K, V, B>
where
    K: Kinds,
    V: SimulationVolume,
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

impl<K, V, B> StepUpdates<K> for Cx<'_, K, V, B>
where
    K: Kinds,
    V: SimulationVolume,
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

impl<K, V, B> Cx<'_, K, V, B>
where
    K: Kinds,
    V: SimulationVolume,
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
                        kind: WriteKind::Set,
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

    pub(crate) fn write(
        &mut self,
        kind: WriteKind,
        pos: BlockPos,
        state: BlockStateId,
        flags: BlockUpdateFlags,
        limit: u16,
    ) {
        let result = match self.volume.access(SectionPos::from(pos)) {
            Access::Write => self.resolve_and_write(kind, pos, state, flags, limit),
            Access::Read | Access::Foreign => {
                let stamp = self.shard.clock.stamp(self.now);
                self.send(
                    stamp,
                    MessageBody::Set {
                        kind,
                        pos,
                        state,
                        flags,
                        limit,
                    },
                );
                return;
            }
            Access::Unloaded => Err(WriteRefusal::Unloaded),
            Access::Outside => Err(WriteRefusal::OutsideWorld),
        };
        if result.is_err() {
            bump(&mut self.out.report.refused_sets);
        }
        self.report(result);
    }

    fn report(&mut self, result: Result<bool, WriteRefusal>) {
        let report = &mut self.out.report;
        match result {
            Ok(true) => bump(&mut report.changed_writes),
            Ok(false) => {}
            Err(refusal) => report.first_refusal = report.first_refusal.or(Some(refusal)),
        }
    }

    fn resolve_and_write(
        &mut self,
        kind: WriteKind,
        pos: BlockPos,
        state: BlockStateId,
        flags: BlockUpdateFlags,
        limit: u16,
    ) -> Result<bool, WriteRefusal> {
        let WriteKind::Adapt { listed } = kind else {
            return Ok(self.set(pos, state, flags, limit));
        };
        let behaviour = self.behaviour;
        let adapted = behaviour
            .adapt_state(state, pos, listed, |at| match self.state(at) {
                Err(Unavailable::Unloaded) => Ok(BlockStateId::AIR),
                read => read,
            })
            .map_err(|_| WriteRefusal::Unloaded)?;
        let changed = self.set(pos, adapted, flags, limit);
        if changed {
            self.shard.follow_ups.push(pos);
        }
        Ok(changed)
    }

    pub(crate) fn run_follow_ups(&mut self) {
        let mut pending = mem::take(&mut self.shard.follow_ups);
        for pos in pending.drain(..) {
            let Ok(state) = self.state(pos) else {
                continue;
            };
            let block = self.facts.of(state).block;
            self.update_neighbours(pos, block, None);
            if self.facts.is(state, FactFlags::ANALOG_OUTPUT) {
                self.update_comparators(pos, block);
            }
        }
        pending.shrink_to(KEPT_POSITIONS);
        self.shard.follow_ups = pending;
    }

    pub(crate) fn write_cells(&mut self, cells: &[CellWrite]) {
        for cell in cells {
            self.write(cell.kind, cell.pos, cell.state, cell.flags, CASCADE_LIMIT);
        }
        self.run_follow_ups();
    }

    pub(crate) fn break_block(&mut self, BreakInput { pos, expected }: BreakInput) {
        let state = match self.state(pos) {
            Ok(state) => state,
            Err(why) => return self.report(Err(why.into())),
        };
        if expected.is_some_and(|expected| expected != state) {
            return;
        }
        let behaviour = self.behaviour;
        let pair = behaviour.other_part(pos, state, |at| self.state(at));
        let hit = self.broken_part(pos, state);
        let other = pair.map(|other| self.broken_part(other.pos, other.state));
        let hit_is_main = pair.is_none_or(|other| other.hit_is_main);
        self.out.broken = Some(Broken {
            hit,
            other,
            hit_is_main,
        });
        let [first, last] = if hit_is_main {
            [other, Some(hit)]
        } else {
            [Some(hit), other]
        };
        for part in [first, last].into_iter().flatten() {
            if part.left != part.state {
                let flags = BlockUpdateFlags::ALL;
                self.write(WriteKind::Set, part.pos, part.left, flags, CASCADE_LIMIT);
            }
        }
    }

    fn broken_part(&self, pos: BlockPos, state: BlockStateId) -> BrokenPart {
        let left = if self.facts.is(state, FactFlags::AIR) {
            state
        } else {
            self.facts.of(state).block_of_fluid
        };
        BrokenPart { pos, state, left }
    }

    pub(crate) fn place(&mut self, place: PlaceInput<'_, impl Occupants>) {
        if let Err(reason) = self.resolve_place(place) {
            self.report(Err(reason));
        }
    }

    fn resolve_place(
        &mut self,
        PlaceInput { write, entities }: PlaceInput<'_, impl Occupants>,
    ) -> Result<(), WriteRefusal> {
        let behaviour = self.behaviour;
        let placement = behaviour.place(&write.request, |at| self.state(at))?;
        let target = placement.target;
        self.volume.access(SectionPos::from(target)).check_write()?;
        if self.obstructed(target, placement.state, write, entities) {
            return Err(WriteRefusal::Obstructed);
        }
        let Some(additional) = placement.additional else {
            let changed = self.set(
                target,
                placement.state,
                BlockUpdateFlags::ALL,
                CASCADE_LIMIT,
            );
            self.report(Ok(changed));
            return Ok(());
        };
        let other = additional.pos;
        if target == other {
            return Err(WriteRefusal::NotPlaceable);
        }
        self.volume.access(SectionPos::from(other)).check_write()?;
        let first = self.stage_part(target, placement.state)?;
        let last = match self.stage_part(other, additional.state) {
            Ok(write) => write,
            Err(reason) => {
                if let Some(write) = first {
                    self.volume.set_block(target, write.old)?;
                }
                return Err(reason);
            }
        };
        let writes = first.into_iter().chain(last);
        self.out.writes.extend(writes.clone());
        for write in writes {
            let current = self.volume.block(write.pos) == Ok(write.new);
            self.notify_removal(write);
            if current && self.holds_block_of(write.pos, write.new) {
                self.after_removal(write, CASCADE_LIMIT);
            }
            self.report(Ok(true));
        }
        Ok(())
    }

    fn stage_part(
        &mut self,
        pos: BlockPos,
        new: BlockStateId,
    ) -> Result<Option<BlockWrite>, WriteRefusal> {
        if self.volume.block(pos)? == new {
            return Ok(None);
        }
        let old = self.volume.set_block(pos, new)?;
        Ok(Some(BlockWrite {
            pos,
            old,
            new,
            flags: BlockUpdateFlags::ALL,
        }))
    }

    fn obstructed(
        &mut self,
        pos: BlockPos,
        state: BlockStateId,
        write: &PlaceWrite,
        entities: &impl Occupants,
    ) -> bool {
        let shape = self.facts.collision_boxes(state);
        let origin = pos.as_dvec3();
        let placed = |bounds: &ShapeBox| {
            Aabb::new(bounds.min.as_dvec3(), bounds.max.as_dvec3()).translate(origin)
        };
        let Some(reach) = shape
            .iter()
            .map(placed)
            .reduce(|all, bounds| Aabb::new(all.min.min(bounds.min), all.max.max(bounds.max)))
        else {
            return false;
        };
        let overlaps = |other: &Aabb| {
            shape
                .iter()
                .map(placed)
                .any(|bounds| bounds.intersects(other))
        };
        if overlaps(&write.bounds) {
            return true;
        }
        let occupants = &mut self.shard.occupants;
        occupants.clear();
        entities.occupants(reach, write.placer, occupants);
        occupants.iter().any(overlaps)
    }

    fn section_is_air(&mut self, pos: BlockPos) -> bool {
        let facts = self.facts;
        let Ok(section) = self.volume.section(SectionPos::from(pos)) else {
            return false;
        };
        section
            .palette(&mut self.shard.palette)
            .iter()
            .all(|(state, _)| facts.is(state, FactFlags::AIR))
    }

    fn holds_block_of(&self, pos: BlockPos, state: BlockStateId) -> bool {
        self.volume
            .block(pos)
            .is_ok_and(|now| self.facts.of(now).block == self.facts.of(state).block)
    }

    fn write_block(
        &mut self,
        pos: BlockPos,
        state: BlockStateId,
        flags: BlockUpdateFlags,
        limit: u16,
    ) -> bool {
        if self.facts.is(state, FactFlags::AIR) && self.section_is_air(pos) {
            return false;
        }
        let Ok(old) = self.volume.set_block(pos, state) else {
            return false;
        };
        if old == state {
            return false;
        }
        let write = BlockWrite {
            pos,
            old,
            new: state,
            flags,
        };
        self.out.writes.push(write);
        self.after_write(write, limit)
    }

    fn after_write(&mut self, write: BlockWrite, limit: u16) -> bool {
        self.notify_removal(write);
        if !self.holds_block_of(write.pos, write.new) {
            return false;
        }
        self.after_removal(write, limit);
        true
    }

    fn notify_removal(&mut self, write: BlockWrite) {
        let BlockWrite {
            pos,
            old,
            new: state,
            flags,
        } = write;
        let behaviour = self.behaviour;
        let moved_by_piston = flags.contains(BlockUpdateFlags::MOVE_BY_PISTON);
        let type_changed = self.facts.of(old).block != self.facts.of(state).block;
        let removal =
            flags.intersects(BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::MOVE_BY_PISTON);
        if (type_changed || self.facts.is(state, FactFlags::RAIL)) && removal && self.fits(pos, old)
        {
            behaviour.removed(self, pos, old, moved_by_piston);
        }
    }

    fn after_removal(&mut self, write: BlockWrite, limit: u16) {
        let BlockWrite {
            pos,
            old,
            new: state,
            flags,
        } = write;
        let behaviour = self.behaviour;
        let moved_by_piston = flags.contains(BlockUpdateFlags::MOVE_BY_PISTON);
        if !flags.contains(BlockUpdateFlags::SKIP_ON_PLACE) && self.fits(pos, state) {
            behaviour.placed(self, pos, state, old, moved_by_piston);
        }
        if self.volume.block(pos).is_ok_and(|now| now == state) {
            if flags.contains(BlockUpdateFlags::NEIGHBORS) {
                self.update_neighbours(pos, self.facts.of(old).block, None);
                if self.facts.is(state, FactFlags::ANALOG_OUTPUT) {
                    self.update_comparators(pos, self.facts.of(state).block);
                }
            }
            if !flags.contains(BlockUpdateFlags::KNOWN_SHAPE) {
                self.emit_indirect_shape_updates(pos, old, flags, limit);
                self.emit_shape_updates(pos, state, flags, limit);
                self.emit_indirect_shape_updates(pos, state, flags, limit);
            }
        }
    }

    pub(crate) fn destroy(&mut self, pos: BlockPos, drops: bool, limit: u16) -> bool {
        let Ok(old) = self.state(pos) else {
            return false;
        };
        if self.facts.is(old, FactFlags::AIR) {
            return false;
        }
        self.out.destroyed.push(Destroyed {
            pos,
            state: old,
            drops,
        });
        let replacement = self.facts.of(old).block_of_fluid;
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
        if !facts.is(state, FactFlags::REDSTONE_WIRE) {
            return;
        }
        for direction in [North, East, South, West] {
            if !facts.of(state).wire.contains(direction) {
                continue;
            }
            let Some(adjacent) = neighbour(pos, direction) else {
                continue;
            };
            if self
                .state(adjacent)
                .is_ok_and(|state| facts.is(state, FactFlags::REDSTONE_WIRE))
            {
                continue;
            }
            for vertical in [Down, Up] {
                let Some(target) = neighbour(adjacent, vertical) else {
                    continue;
                };
                if !self
                    .state(target)
                    .is_ok_and(|state| facts.is(state, FactFlags::REDSTONE_WIRE))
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
            if facts.is(state, FactFlags::COMPARATOR) {
                self.update_neighbour_with_state(target, state, source, Movement::InPlace);
                continue;
            }
            if !facts.is(state, FactFlags::REDSTONE_CONDUCTOR) {
                continue;
            }
            let Some(far) = neighbour(target, direction) else {
                continue;
            };
            let Ok(far_state) = self.state(far) else {
                continue;
            };
            if facts.is(far_state, FactFlags::COMPARATOR) {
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
            && self.facts.is(current, FactFlags::REDSTONE_WIRE)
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
        if self.facts.is(next, FactFlags::AIR) {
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
