use crate::SimulationVolume;
use crate::access::SimulatedSections;
use crate::cx::{Cx, Lane, bump};
use crate::message::{Message, MessageBody, PlaceWrite};
use crate::output::{StepError, StepOutput};
use crate::shard::{Env, Phase, PhaseInput, StepAt, StepState};
use mcrs_minecraft_block_behaviour::{BlockBehaviour, BlockFacts};
use mcrs_minecraft_collision_query::BodyView;
use mcrs_minecraft_random_tick::TickKey;
use mcrs_minecraft_scheduled_tick::Kinds;
use mcrs_minecraft_simulation_queue::Collected;
use mcrs_minecraft_simulation_queue::OrderingPolicy;
use mcrs_minecraft_simulation_queue::{BlockEvent, Drained};
use mcrs_minecraft_volume::{Access, Volume};
use mcrs_voxel::SectionPos;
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

fn validate<K: Kinds, V: Volume>(volume: &V, inbound: &[Message<K>]) -> Result<(), StepError> {
    for message in inbound {
        let section = message.section();
        if matches!(volume.access(section), Access::Read | Access::Foreign) {
            return Err(StepError::NotOwned { section });
        }
    }
    Ok(())
}

pub fn step<K, V, F, B, P, O>(
    state: StepState<'_, K>,
    at: StepAt,
    volume: &mut V,
    env: &Env<'_, F, B, P, O>,
    input: PhaseInput<'_, K>,
    out: &mut StepOutput<K>,
) -> Result<(), StepError>
where
    K: Kinds,
    V: SimulationVolume,
    F: BlockFacts<K>,
    B: BlockBehaviour<K>,
    O: BodyView,
    P: OrderingPolicy,
{
    state.shard.chain.reset();
    validate(&*volume, input.inbound)?;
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

fn ingress<K, V, F, B, O>(cx: &mut Cx<'_, K, V, F, B, O>, input: PhaseInput<'_, K>)
where
    K: Kinds,
    V: SimulationVolume,
    F: BlockFacts<K>,
    B: BlockBehaviour<K>,
    O: BodyView,
{
    let mut rest = input.inbound;
    while let Some((first, tail)) = rest.split_first() {
        if !is_update(first) {
            apply(cx, *first, input.places);
            rest = tail;
            continue;
        }
        let length = rest.iter().take_while(|message| is_update(message)).count();
        let Some((run, after)) = rest.split_at_checked(length) else {
            return;
        };
        cx.seed_chain(run);
        rest = after;
    }
    cx.run_follow_ups(None);
}

fn block_phase<K, V, F, B, P, O>(cx: &mut Cx<'_, K, V, F, B, O>, policy: &P)
where
    K: Kinds,
    V: SimulationVolume,
    F: BlockFacts<K>,
    B: BlockBehaviour<K>,
    O: BodyView,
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
        run_block_tick(cx, *tick);
    }
    cx.shard.ticking.clear();
    collected.clear();
    cx.shard.collected_blocks = collected;
}

fn fluid_phase<K, V, F, B, P, O>(cx: &mut Cx<'_, K, V, F, B, O>, policy: &P)
where
    K: Kinds,
    V: SimulationVolume,
    F: BlockFacts<K>,
    B: BlockBehaviour<K>,
    O: BodyView,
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
        run_fluid_tick(cx, *tick);
    }
    collected.clear();
    cx.shard.collected_fluids = collected;
}

fn event_phase<K, V, F, B, O>(cx: &mut Cx<'_, K, V, F, B, O>)
where
    K: Kinds,
    V: SimulationVolume,
    F: BlockFacts<K>,
    B: BlockBehaviour<K>,
    O: BodyView,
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
            Drained::Event(queued) => deliver(cx, queued.event),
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

pub(crate) fn apply<K, V, F, B, O>(
    cx: &mut Cx<'_, K, V, F, B, O>,
    message: Message<K>,
    places: &[PlaceWrite],
) where
    K: Kinds,
    V: SimulationVolume,
    F: BlockFacts<K>,
    B: BlockBehaviour<K>,
    O: BodyView,
{
    cx.shard.clock.observe(message.stamp);
    let sequence = message.stamp;
    match message.body {
        MessageBody::Set {
            id,
            kind,
            pos,
            state,
            flags,
            limit,
        } => cx.write(id, kind, pos, state, flags, limit),
        MessageBody::Place {
            id,
            clicked,
            index,
            limit,
        } => {
            let write = usize::try_from(index)
                .ok()
                .and_then(|index| places.get(index));
            cx.place(id, clicked, limit, write);
        }
        MessageBody::BlockTick {
            pos,
            block,
            due,
            priority,
        } => {
            if cx.lane_for_tick(pos) == Lane::Own {
                cx.push_block_tick(
                    pos,
                    block,
                    TickKey {
                        due,
                        priority,
                        sequence,
                    },
                );
            } else {
                bump(&mut cx.out.report.unaccepted_ticks);
            }
        }
        MessageBody::FluidTick {
            pos,
            fluid,
            due,
            priority,
        } => {
            if cx.lane_for_tick(pos) == Lane::Own {
                cx.push_fluid_tick(
                    pos,
                    fluid,
                    TickKey {
                        due,
                        priority,
                        sequence,
                    },
                );
            } else {
                bump(&mut cx.out.report.unaccepted_ticks);
            }
        }
        MessageBody::Event(event) => {
            if cx.lane_for_event(event.pos) == Lane::Own {
                cx.push_event(sequence, event);
            } else {
                bump(&mut cx.out.report.unloaded_drops);
            }
        }
        MessageBody::Update(_) => {}
    }
}

pub(crate) fn run_block_tick<K, V, F, B, O>(
    cx: &mut Cx<'_, K, V, F, B, O>,
    tick: Collected<K::Block>,
) where
    K: Kinds,
    V: SimulationVolume,
    F: BlockFacts<K>,
    B: BlockBehaviour<K>,
    O: BodyView,
{
    cx.shard.ticking.remove(&(tick.pos, tick.kind));
    let behaviour = cx.behaviour;
    if let Ok(state) = cx.state(tick.pos)
        && cx.facts.block_of(state) == tick.kind
    {
        behaviour.block_tick(cx, tick.pos, state);
    }
}

pub(crate) fn run_fluid_tick<K, V, F, B, O>(
    cx: &mut Cx<'_, K, V, F, B, O>,
    tick: Collected<K::Fluid>,
) where
    K: Kinds,
    V: SimulationVolume,
    F: BlockFacts<K>,
    B: BlockBehaviour<K>,
    O: BodyView,
{
    let behaviour = cx.behaviour;
    if let Ok(state) = cx.state(tick.pos)
        && cx.facts.fluid_of(state) == Some(tick.kind)
    {
        behaviour.fluid_tick(cx, tick.pos, state, tick.kind);
    }
}

pub(crate) fn deliver<K, V, F, B, O>(cx: &mut Cx<'_, K, V, F, B, O>, event: BlockEvent<K::Block>)
where
    K: Kinds,
    V: SimulationVolume,
    F: BlockFacts<K>,
    B: BlockBehaviour<K>,
    O: BodyView,
{
    let behaviour = cx.behaviour;
    if let Ok(state) = cx.state(event.pos)
        && cx.facts.block_of(state) == event.block
        && behaviour.block_event(cx, event.pos, state, event.a, event.b)
    {
        cx.out.delivered.push(event);
    }
}
