use crate::behaviour::{BlockBehaviour, BlockFacts};
use crate::chain::{Frame, has_direction_after, neighbour, next_direction};
use crate::cx::{Cx, bump};
use crate::message::{ChainOrigin, Message, MessageBody, UpdateRequest};
use crate::output::{BlockWrite, Destroyed};
use crate::scalar::GameTick;
use crate::step_blocks::StepBlocks;
use crate::step_schedule::StepSchedule;
use crate::step_updates::StepUpdates;
use crate::step_writes::StepWrites;
use crate::{BlockUpdateFlags, SimulationVolume};
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_scheduled_tick::{Kinds, TickUrgency};
use mcrs_minecraft_volume::{Access, SectionBlocks, Unavailable};
use mcrs_voxel::{BlockPos, BlockStateId, SectionPos};

use Direction::{Down, East, North, South, Up, West};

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
