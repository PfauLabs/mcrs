use crate::SimulationVolume;
use crate::access::SimulatedSections;
use crate::cx::{Cx, Lane, bump};
use crate::message::{CellWrite, Message, MessageBody};
use crate::output::{StepError, StepOutput};
use crate::shard::{Env, Phase, PlaceInput, StepAt, StepState};
use mcrs_minecraft_block_behaviour::{BlockBehaviour, BlockFacts};
use mcrs_minecraft_collision_query::Occupants;
use mcrs_minecraft_random_tick::{GameTick, TickKey};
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
        check_owned(volume, message.section())?;
    }
    Ok(())
}

fn check_owned<V: Volume>(volume: &V, section: SectionPos) -> Result<(), StepError> {
    match volume.access(section) {
        Access::Read | Access::Foreign => Err(StepError::NotOwned { section }),
        Access::Write | Access::Unloaded | Access::Outside => Ok(()),
    }
}

pub fn step<K, V, F, B, P>(
    state: StepState<'_, K>,
    at: StepAt,
    volume: &mut V,
    env: &Env<'_, F, B, P>,
    inbound: &[Message<K>],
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
    validate(&*volume, inbound)?;
    let mut cx = Cx::new(state, volume, out, env, at.now);
    ingress(&mut cx, inbound);
    match at.phase {
        Phase::Ingress => {}
        Phase::BlockTicks => block_phase(&mut cx, env.policy),
        Phase::FluidTicks => fluid_phase(&mut cx, env.policy),
        Phase::BlockEvents => event_phase(&mut cx),
    }
    Ok(())
}

pub fn write_cells<K, V, F, B, P>(
    state: StepState<'_, K>,
    now: GameTick,
    volume: &mut V,
    env: &Env<'_, F, B, P>,
    cells: &[CellWrite],
    limit: u16,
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
    for cell in cells {
        check_owned(&*volume, SectionPos::from(cell.pos))?;
    }
    let mut cx = Cx::new(state, volume, out, env, now);
    for cell in cells {
        cx.write(cell.kind, cell.pos, cell.state, cell.flags, limit);
    }
    cx.run_follow_ups();
    Ok(())
}

pub fn place<K, V, F, B, P, O>(
    state: StepState<'_, K>,
    now: GameTick,
    volume: &mut V,
    env: &Env<'_, F, B, P>,
    input: PlaceInput<'_, O>,
    out: &mut StepOutput<K>,
) -> Result<(), StepError>
where
    K: Kinds,
    V: SimulationVolume,
    F: BlockFacts<K>,
    B: BlockBehaviour<K>,
    P: OrderingPolicy,
    O: Occupants,
{
    state.shard.chain.reset();
    check_owned(&*volume, SectionPos::from(input.write.request.clicked))?;
    let mut cx = Cx::new(state, volume, out, env, now);
    cx.place(input);
    Ok(())
}

fn is_update<K: Kinds>(message: &Message<K>) -> bool {
    matches!(message.body, MessageBody::Update(_))
}

fn ingress<K, V, F, B>(cx: &mut Cx<'_, K, V, F, B>, inbound: &[Message<K>])
where
    K: Kinds,
    V: SimulationVolume,
    F: BlockFacts<K>,
    B: BlockBehaviour<K>,
{
    let mut rest = inbound;
    while let Some((first, tail)) = rest.split_first() {
        if !is_update(first) {
            apply(cx, *first);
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
    cx.run_follow_ups();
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
        run_block_tick(cx, *tick);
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
        run_fluid_tick(cx, *tick);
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

pub(crate) fn apply<K, V, F, B>(cx: &mut Cx<'_, K, V, F, B>, message: Message<K>)
where
    K: Kinds,
    V: SimulationVolume,
    F: BlockFacts<K>,
    B: BlockBehaviour<K>,
{
    cx.shard.clock.observe(message.stamp);
    let sequence = message.stamp;
    match message.body {
        MessageBody::Set {
            kind,
            pos,
            state,
            flags,
            limit,
        } => cx.write(kind, pos, state, flags, limit),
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

pub(crate) fn run_block_tick<K, V, F, B>(cx: &mut Cx<'_, K, V, F, B>, tick: Collected<K::Block>)
where
    K: Kinds,
    V: SimulationVolume,
    F: BlockFacts<K>,
    B: BlockBehaviour<K>,
{
    cx.shard.ticking.remove(&(tick.pos, tick.kind));
    let behaviour = cx.behaviour;
    if let Ok(state) = cx.state(tick.pos)
        && cx.facts.block_of(state) == tick.kind
    {
        behaviour.block_tick(cx, tick.pos, state);
    }
}

pub(crate) fn run_fluid_tick<K, V, F, B>(cx: &mut Cx<'_, K, V, F, B>, tick: Collected<K::Fluid>)
where
    K: Kinds,
    V: SimulationVolume,
    F: BlockFacts<K>,
    B: BlockBehaviour<K>,
{
    let behaviour = cx.behaviour;
    if let Ok(state) = cx.state(tick.pos)
        && cx.facts.fluid_of(state) == Some(tick.kind)
    {
        behaviour.fluid_tick(cx, tick.pos, state, tick.kind);
    }
}

pub(crate) fn deliver<K, V, F, B>(cx: &mut Cx<'_, K, V, F, B>, event: BlockEvent<K::Block>)
where
    K: Kinds,
    V: SimulationVolume,
    F: BlockFacts<K>,
    B: BlockBehaviour<K>,
{
    let behaviour = cx.behaviour;
    if let Ok(state) = cx.state(event.pos)
        && cx.facts.block_of(state) == event.block
        && behaviour.block_event(cx, event.pos, state, event.a, event.b)
    {
        cx.out.delivered.push(event);
    }
}
