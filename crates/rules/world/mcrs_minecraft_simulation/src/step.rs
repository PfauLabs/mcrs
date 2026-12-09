use crate::SimulationVolume;
use crate::access::{PartitionKind, SimulatedSections};
use crate::cx::{Cx, Lane, bump};
use crate::message::{Message, MessageBody};
use crate::output::{StepError, StepOutput};
use crate::shard::{Env, Phase, PhaseInput, StepAt, StepState};
use mcrs_minecraft_block_behaviour::{BlockBehaviour, BlockFacts};
use mcrs_minecraft_random_tick::TickKey;
use mcrs_minecraft_scheduled_tick::Kinds;
use mcrs_minecraft_simulation_queue::Collected;
use mcrs_minecraft_simulation_queue::OrderingPolicy;
use mcrs_minecraft_simulation_queue::{BlockEvent, Drained};
use mcrs_minecraft_volume::{Access, Volume};
use mcrs_voxel::SectionPos;
use rustc_hash::FxHashMap;
use std::mem::take;

fn runs_ticks<V: SimulatedSections>(volume: &V, section: SectionPos) -> bool {
    volume.access(section) == Access::Write
        && volume
            .properties(section)
            .contains(crate::SectionProperties::RUNS_SCHEDULED_TICKS)
}

fn delivers_events<V: SimulatedSections>(volume: &V, section: SectionPos) -> bool {
    volume.access(section) == Access::Write
        && volume
            .properties(section)
            .contains(crate::SectionProperties::DELIVERS_BLOCK_EVENTS)
}

fn validate<K: Kinds, V: Volume>(
    volume: &V,
    kind: PartitionKind,
    inbound: &[Message<K>],
) -> Result<(), StepError> {
    for message in inbound {
        let section = message.section();
        if matches!(volume.access(section), Access::Read | Access::Foreign) {
            return Err(StepError::NotOwned { section });
        }
        let queued = !matches!(
            message.body,
            MessageBody::Set { .. } | MessageBody::Update(_)
        );
        if kind == PartitionKind::Cell && queued {
            return Err(StepError::NoQueues { section });
        }
    }
    Ok(())
}

pub fn step<K, V, F, B, P>(
    state: StepState<'_, K>,
    at: StepAt,
    volume: &mut V,
    env: &Env<'_, F, B, P>,
    input: PhaseInput<'_, K>,
    out: &mut StepOutput<K>,
) -> Result<(), StepError>
where
    K: Kinds,
    V: SimulationVolume,
    F: BlockFacts<K>,
    B: BlockBehaviour<K>,
    P: OrderingPolicy,
{
    state.shard.chain.reset();
    validate(&*volume, env.kind, input.inbound)?;
    let mut cx = Cx::new(state, volume, out, env, at.now);
    ingress(&mut cx, input);
    match at.phase {
        Phase::Ingress => {}
        Phase::BlockTicks => block_phase(&mut cx, env.policy),
        Phase::FluidTicks => fluid_phase(&mut cx, env.policy),
        Phase::BlockEvents => event_phase(&mut cx),
    }
    Ok(())
}

fn is_update<K: Kinds>(message: &Message<K>) -> bool {
    matches!(message.body, MessageBody::Update(_))
}

fn ingress<K, V, F, B>(cx: &mut Cx<'_, K, V, F, B>, input: PhaseInput<'_, K>)
where
    K: Kinds,
    V: SimulationVolume,
    F: BlockFacts<K>,
    B: BlockBehaviour<K>,
{
    let mut carried = FxHashMap::default();
    let mut rest = input.inbound;
    while let Some((first, tail)) = rest.split_first() {
        if !is_update(first) {
            cx.apply(*first);
            rest = tail;
            continue;
        }
        let length = rest
            .iter()
            .take_while(|message| is_update(message) && message.origin == first.origin)
            .count();
        let Some((run, after)) = rest.split_at_checked(length) else {
            return;
        };
        let offered = carried.get(&first.origin).copied().unwrap_or_else(|| {
            input
                .ledgers
                .iter()
                .filter(|ledger| ledger.origin == first.origin)
                .map(|ledger| ledger.offered)
                .max()
                .unwrap_or(0)
        });
        let ended = cx.seed_chain(first.origin, offered, run);
        carried.insert(first.origin, ended);
        rest = after;
    }
}

fn block_phase<K, V, F, B, P>(cx: &mut Cx<'_, K, V, F, B>, policy: &P)
where
    K: Kinds,
    V: SimulationVolume,
    F: BlockFacts<K>,
    B: BlockBehaviour<K>,
    P: OrderingPolicy,
{
    let mut collected = take(&mut cx.shard.collected_blocks);
    let volume = &*cx.volume;
    policy.collect_due(
        cx.block_ticks,
        cx.now,
        cx.config.tick_budget,
        |section| runs_ticks(volume, section),
        &mut cx.shard.scratch,
        &mut collected,
    );
    cx.shard.ticking.clear();
    cx.shard
        .ticking
        .extend(collected.iter().map(|tick| (tick.pos, tick.kind)));
    for tick in &collected {
        cx.run_block_tick(*tick);
    }
    cx.shard.ticking.clear();
    collected.clear();
    cx.shard.collected_blocks = collected;
}

fn fluid_phase<K, V, F, B, P>(cx: &mut Cx<'_, K, V, F, B>, policy: &P)
where
    K: Kinds,
    V: SimulationVolume,
    F: BlockFacts<K>,
    B: BlockBehaviour<K>,
    P: OrderingPolicy,
{
    let mut collected = take(&mut cx.shard.collected_fluids);
    let volume = &*cx.volume;
    policy.collect_due(
        cx.fluid_ticks,
        cx.now,
        cx.config.tick_budget,
        |section| runs_ticks(volume, section),
        &mut cx.shard.scratch,
        &mut collected,
    );
    for tick in &collected {
        cx.run_fluid_tick(*tick);
    }
    collected.clear();
    cx.shard.collected_fluids = collected;
}

fn event_phase<K, V, F, B>(cx: &mut Cx<'_, K, V, F, B>)
where
    K: Kinds,
    V: SimulationVolume,
    F: BlockFacts<K>,
    B: BlockBehaviour<K>,
{
    loop {
        let volume = &*cx.volume;
        let next = cx
            .shard
            .events
            .next_eligible(cx.config.event_drain_bound, |section| {
                delivers_events(volume, section)
            });
        match next {
            Drained::Event(queued) => cx.deliver(queued.event),
            Drained::Done(end) => {
                let report = &mut cx.out.report;
                report.events_deferred = report.events_deferred.saturating_add(end.deferred);
                report.events_left_by_bound = report
                    .events_left_by_bound
                    .saturating_add(end.left_by_bound);
                return;
            }
        }
    }
}

impl<K, V, F, B> Cx<'_, K, V, F, B>
where
    K: Kinds,
    V: SimulationVolume,
    F: BlockFacts<K>,
    B: BlockBehaviour<K>,
{
    pub(crate) fn apply(&mut self, message: Message<K>) {
        self.shard.clock.observe(message.stamp);
        let sequence = message.stamp;
        match message.body {
            MessageBody::Set {
                pos,
                state,
                flags,
                limit,
            } => {
                self.set(pos, state, flags, limit);
            }
            MessageBody::BlockTick {
                pos,
                block,
                due,
                priority,
            } => {
                if self.lane_for_tick(pos) == Lane::Own {
                    self.push_block_tick(
                        pos,
                        block,
                        TickKey {
                            due,
                            priority,
                            sequence,
                        },
                    );
                } else {
                    bump(&mut self.out.report.unaccepted_ticks);
                }
            }
            MessageBody::FluidTick {
                pos,
                fluid,
                due,
                priority,
            } => {
                if self.lane_for_tick(pos) == Lane::Own {
                    self.push_fluid_tick(
                        pos,
                        fluid,
                        TickKey {
                            due,
                            priority,
                            sequence,
                        },
                    );
                } else {
                    bump(&mut self.out.report.unaccepted_ticks);
                }
            }
            MessageBody::Event(event) => {
                if self.lane_for_event(event.pos) == Lane::Own {
                    self.push_event(sequence, event);
                } else {
                    bump(&mut self.out.report.unloaded_drops);
                }
            }
            MessageBody::Update(_) => {}
        }
    }

    pub(crate) fn run_block_tick(&mut self, tick: Collected<K::Block>) {
        self.shard.ticking.remove(&(tick.pos, tick.kind));
        let behaviour = self.behaviour;
        if let Ok(state) = self.state(tick.pos)
            && self.facts.block_of(state) == tick.kind
        {
            behaviour.block_tick(self, tick.pos, state);
        }
    }

    pub(crate) fn run_fluid_tick(&mut self, tick: Collected<K::Fluid>) {
        let behaviour = self.behaviour;
        if let Ok(state) = self.state(tick.pos)
            && self.facts.fluid_of(state) == Some(tick.kind)
        {
            behaviour.fluid_tick(self, tick.pos, state, tick.kind);
        }
    }

    pub(crate) fn deliver(&mut self, event: BlockEvent<K::Block>) {
        let behaviour = self.behaviour;
        if let Ok(state) = self.state(event.pos)
            && self.facts.block_of(state) == event.block
            && behaviour.block_event(self, event.pos, state, event.a, event.b)
        {
            self.out.delivered.push(event);
        }
    }
}
