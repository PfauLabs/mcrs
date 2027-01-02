use std::mem;

use glam::DVec3;
use mcrs_minecraft_collision_query::EntityColliders;
use mcrs_minecraft_collision_query::Scratch;
use mcrs_minecraft_collision_query::View;
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_collision_world::BlockOverlay;
use mcrs_minecraft_collision_world::CollisionWorld;
use mcrs_minecraft_entity_tick::BlockAction;
use mcrs_minecraft_entity_tick::Side;
use mcrs_minecraft_player_motion_state::PlayerState;
use mcrs_minecraft_player_tick::PlayerInput;
use mcrs_minecraft_player_tick::tick_player;
use mcrs_voxel::BlockPos;
use mcrs_voxel::BlockStateId;
use rustc_hash::FxHashMap;

use crate::ClientTick;
use crate::Limits;
use crate::Pusher;
use crate::kept_changes::KeptChanges;
use crate::push_bound::PushBound;

const SILENT_DISTANCE: f64 = 2.0e-4;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Candidate {
    pub(crate) state: PlayerState,
    pub(crate) applied: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Record {
    pub(crate) start: Vec<Candidate>,
    pub(crate) tick: ClientTick,
    pub(crate) reference: DVec3,
    pub(crate) explored: bool,
}

pub(crate) struct Context<'a, W, B> {
    pub(crate) view: View<'a, W, B>,
    pub(crate) pushers: &'a [Pusher],
    pub(crate) kept: &'a KeptChanges,
    pub(crate) limits: &'a Limits,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Work {
    trials: Vec<Trial>,
    pub(crate) undone: FxHashMap<BlockPos, BlockStateId>,
    pub(crate) pushers: Vec<Pusher>,
    pub(crate) actions: Vec<BlockAction>,
    pub(crate) scratch: Scratch,
    pub(crate) matched: Vec<Candidate>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Search {
    First,
    All,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Stop {
    Steps,
    Unbounded,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Scored {
    pub(crate) candidate: Candidate,
    pub(crate) offset: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Trial {
    start: usize,
    applied: u64,
    sprint: Option<bool>,
    flight: Option<bool>,
    item_use: Option<bool>,
    differs: u64,
}

pub(crate) fn run_tick<W: CollisionWorld, B: EntityColliders>(
    context: &Context<'_, W, B>,
    record: &mut Record,
    search: Search,
    steps: &mut u32,
    work: &mut Work,
) -> Result<Option<Scored>, Stop> {
    let mut trials = mem::take(&mut work.trials);
    plan(record, &mut trials);
    let result = run_trials(context, record, &trials, search, steps, work);
    work.trials = trials;
    let (best, explored) = result?;
    record.explored = explored;
    Ok(best)
}

fn run_trials<W: CollisionWorld, B: EntityColliders>(
    context: &Context<'_, W, B>,
    record: &Record,
    trials: &[Trial],
    search: Search,
    steps: &mut u32,
    work: &mut Work,
) -> Result<(Option<Scored>, bool), Stop> {
    let reported = record.tick.reported;
    work.matched.clear();
    let mut best: Option<Scored> = None;
    for (index, trial) in trials.iter().enumerate() {
        let Some(from) = record.start.get(trial.start) else {
            continue;
        };
        let mut state = from.state;
        context.kept.apply(&mut state, from.applied, trial.applied);
        trial.set(&mut state);
        let mut candidate = Candidate {
            state,
            applied: trial.applied,
        };
        let score = run_trial(context, record, &mut candidate, steps, work)?;
        if best.is_none_or(|best| score.offset < best.offset) {
            best = Some(Scored {
                candidate,
                offset: score.offset,
            });
        }
        if !score.matches {
            continue;
        }
        if let Some(position) = reported.position {
            candidate.state.body.position = position;
        }
        let flags = candidate.state.body.flags;
        let flags_match = flags.on_ground == reported.on_ground
            && flags.horizontal_collision == reported.horizontal_collision;
        if search == Search::First && flags_match {
            work.matched.clear();
            work.matched.push(candidate);
            return Ok((best, index + 1 == trials.len()));
        }
        if !work.matched.contains(&candidate) {
            work.matched.push(candidate);
        }
    }
    Ok((best, true))
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Score {
    offset: f64,
    matches: bool,
}

fn run_trial<W: CollisionWorld, B: EntityColliders>(
    context: &Context<'_, W, B>,
    record: &Record,
    candidate: &mut Candidate,
    steps: &mut u32,
    work: &mut Work,
) -> Result<Score, Stop> {
    let tick = &record.tick;
    let limits = context.limits;
    let start = candidate.state;
    let bound = push_bound(context, tick, &start, work)?;
    context.kept.undo_from(candidate.applied, &mut work.undone);
    let world = BlockOverlay {
        base: context.view.world,
        blocks: &work.undone,
    };
    let view = View::new(&world, context.view.colliders, context.view.tables);
    let mut input = PlayerInput {
        push: DVec3::ZERO,
        ..tick.input
    };
    let mut step = |input: &PlayerInput, out: &mut PlayerState| {
        if *steps >= limits.max_steps_per_tick {
            return Err(Stop::Steps);
        }
        *steps = steps.saturating_add(1);
        tick_player(
            view,
            Side::OwnClient,
            &start,
            input,
            out,
            &mut work.actions,
            &mut work.scratch,
        );
        work.actions.clear();
        Ok(())
    };
    step(&input, &mut candidate.state)?;
    let Some(position) = tick.reported.position else {
        let distance = candidate.state.body.position.distance(record.reference);
        let tolerance = SILENT_DISTANCE + bound.reach();
        return Ok(Score {
            offset: (distance - tolerance).max(0.0),
            matches: distance <= tolerance + limits.offset_threshold,
        });
    };
    input.push = bound.clamp(position - candidate.state.body.position);
    if input.push != DVec3::ZERO {
        step(&input, &mut candidate.state)?;
    }
    let offset = candidate.state.body.position.distance(position);
    Ok(Score {
        offset,
        matches: offset < limits.offset_threshold,
    })
}

fn push_bound<W, B>(
    context: &Context<'_, W, B>,
    tick: &ClientTick,
    start: &PlayerState,
    work: &mut Work,
) -> Result<PushBound, Stop> {
    let facts = tick.input.facts;
    if facts.spectator || facts.passenger {
        return Ok(PushBound::default());
    }
    let dimensions = start.attributes.player_dimensions(start.pose);
    let player = Aabb::of_entity(start.body.position, dimensions.width, dimensions.height);
    let near = player
        .expand_towards(start.body.velocity)
        .inflate(DVec3::splat(1.0));
    work.pushers.clear();
    work.pushers.extend(
        context
            .pushers
            .iter()
            .filter(|pusher| pusher.hull().intersects(&near)),
    );
    PushBound::of(&work.pushers, &player, start.body.position, context.limits)
        .ok_or(Stop::Unbounded)
}

fn plan(record: &Record, trials: &mut Vec<Trial>) {
    trials.clear();
    let tick = &record.tick;
    for (start, candidate) in record.start.iter().enumerate() {
        let low = candidate.applied.max(tick.changes.applied);
        let high = tick.changes.seen.max(low);
        let state = &candidate.state;
        let sprints = Options::new(tick.sprint, state.sprint0, Primary::New);
        let flights = Options::new(tick.flight, state.flight0, Primary::NewWhenOn);
        let item_uses = Options::new(tick.item_use, state.item_use.using, Primary::New);
        let first = trials.len();
        for applied in (low..=high).rev() {
            for combination in 0..sprints.count() * flights.count() * item_uses.count() {
                let (sprint, sprint_differs) = sprints.get(combination % sprints.count());
                let rest = combination / sprints.count();
                let (flight, flight_differs) = flights.get(rest % flights.count());
                let (item_use, item_differs) = item_uses.get(rest / flights.count());
                trials.push(Trial {
                    start,
                    applied,
                    sprint,
                    flight,
                    item_use,
                    differs: high - applied + sprint_differs + flight_differs + item_differs,
                });
            }
        }
        if let Some(group) = trials.get_mut(first..) {
            group.sort_by_key(|trial| trial.differs);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Primary {
    New,
    NewWhenOn,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Options {
    change: Option<bool>,
    change_first: bool,
}

impl Options {
    fn new(new: Option<bool>, old: bool, primary: Primary) -> Self {
        let change = new.filter(|&new| new != old);
        Self {
            change,
            change_first: change.is_some_and(|new| new || primary == Primary::New),
        }
    }

    fn count(&self) -> usize {
        if self.change.is_some() { 2 } else { 1 }
    }

    fn get(&self, index: usize) -> (Option<bool>, u64) {
        let second = index > 0;
        let value = if second == self.change_first {
            None
        } else {
            self.change
        };
        (value, u64::from(second))
    }
}

impl Trial {
    fn set(&self, state: &mut PlayerState) {
        if let Some(sprint) = self.sprint {
            state.sprint0 = sprint;
        }
        if let Some(flight) = self.flight {
            state.flight0 = flight;
        }
        if let Some(using) = self.item_use {
            state.item_use.using = using;
        }
    }
}
