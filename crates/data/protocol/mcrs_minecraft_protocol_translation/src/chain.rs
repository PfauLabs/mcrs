use alloc::vec::Vec;
use core::mem;

use mcrs_minecraft_protocol::bytes::BytesMut;
use mcrs_minecraft_protocol::frame::{PacketFrame, Translated};
use mcrs_minecraft_protocol::{ConnectionState, Encode, EndpointProfile, VarInt};
use mcrs_minecraft_protocol_translation_core::{
    FACT_RECORD, Frame, HopContext, Phase, Records, SessionState, TranslateError, next_record,
    put_record, renumber, split_id,
};

use crate::session::{HopStates, Session};

const BODY_ARENA: usize = 4096;
const KEPT_CAPACITY: usize = 64 * 1024;

pub type Stage = fn(
    &HopContext,
    &mut SessionState,
    &mut HopStates,
    Phase,
    Frame<'_>,
    Records<'_>,
) -> Result<Translated, TranslateError>;

pub type LevelEnd =
    fn(&HopContext, &mut SessionState, &mut HopStates, Records<'_>) -> Result<(), TranslateError>;

#[derive(Clone, Copy, Debug)]
pub struct HopRules {
    pub profile: fn() -> Option<&'static EndpointProfile>,
    pub down: Stage,
    pub up: Stage,
    pub session_scope: fn(Phase, i32) -> bool,
    pub level_end: Option<LevelEnd>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Pass {
    Down,
    SessionDown,
    Up,
}

#[derive(Clone, Copy)]
struct Lane {
    pass: Pass,
    phase: Phase,
}

#[derive(Clone, Copy)]
enum Side {
    First,
    Second,
}

#[derive(Clone, Copy)]
enum Ran<'a> {
    Frame(Frame<'a>),
    Records(Side),
}

enum Step {
    Renumbered(i32),
    Written,
}

pub fn down(
    route: &[HopRules],
    session: &mut Session,
    packet: &[u8],
    records: &mut BytesMut,
) -> Result<Translated, TranslateError> {
    let Frame { id, body } = split_id(packet)?;
    let phase = session.shared.phase;
    let passage = session
        .shared
        .passage(session.shared.source_down, id, body)?;
    session.pass(passage);
    let start = records.len();
    let scoped = session_scope(route, &session.hops, phase, id);
    if !scoped {
        session.shared.track_entities(phase, id, body)?;
    }
    let written = if scoped {
        (-1i32)
            .checked_sub(id)
            .filter(|mark| *mark != FACT_RECORD)
            .ok_or(TranslateError::Internal)
            .and_then(|mark| put_record(records, mark, body))
            .map(|()| Translated::Written)
    } else {
        let ran = chain(route, session, Pass::Down, phase, Frame { id, body });
        ran.and_then(|ran| match ran {
            Ran::Frame(Frame { id: target, .. }) if target == id => Ok(Translated::Unchanged),
            Ran::Frame(Frame { id: target, .. }) => {
                put_record(records, target, body).map(|()| Translated::Written)
            }
            Ran::Records(side) => {
                records.extend_from_slice(buffer(&session.chain, side));
                Ok(Translated::Written)
            }
        })
    };
    let state = &mut session.shared;
    let written = written.and_then(|written| publish_facts(state, id, body, records, written));
    match written {
        Ok(Translated::Written) => {
            state.counters.translated = state.counters.translated.saturating_add(1);
        }
        Ok(Translated::Unchanged) => {}
        Err(_) => records.truncate(start),
    }
    session.release_large_buffers(KEPT_CAPACITY);
    written
}

fn publish_facts(
    state: &mut SessionState,
    id: i32,
    body: &[u8],
    records: &mut BytesMut,
    written: Translated,
) -> Result<Translated, TranslateError> {
    if state.writer_facts.is_published() {
        return Ok(written);
    }
    if written == Translated::Unchanged {
        put_record(records, id, body)?;
    }
    state.writer_facts.publish(records)?;
    Ok(Translated::Written)
}

pub fn session_down(
    route: &[HopRules],
    session: &mut Session,
    packet: &[u8],
    records: &mut BytesMut,
) -> Result<Translated, TranslateError> {
    let Frame { id, body } = split_id(packet)?;
    if id == FACT_RECORD {
        session.shared.writer_facts.read(body)?;
        return Ok(Translated::Written);
    }
    let phase = session.shared.phase;
    if id >= 0 {
        let passage = session
            .shared
            .passage(session.shared.target_down, id, body)?;
        let start = records.len();
        let ended = if passage.ends_level() {
            end_level(route, session, records)
        } else {
            Ok(false)
        };
        let ended = ended.and_then(|ended| {
            if ended {
                put_record(records, id, body)?;
            }
            Ok(ended)
        });
        let ended = match ended {
            Ok(ended) => ended,
            Err(error) => {
                records.truncate(start);
                return Err(error);
            }
        };
        session.pass(passage);
        return Ok(if ended {
            Translated::Written
        } else {
            Translated::Unchanged
        });
    }
    let source = (-1i32).checked_sub(id).ok_or(TranslateError::Internal)?;
    session.shared.track_entities(phase, source, body)?;
    let start = records.len();
    let ran = chain(
        route,
        session,
        Pass::SessionDown,
        phase,
        Frame { id: source, body },
    );
    let written = ran.and_then(|ran| match ran {
        Ran::Frame(Frame { id: target, .. }) => put_record(records, target, body),
        Ran::Records(side) => {
            records.extend_from_slice(buffer(&session.chain, side));
            Ok(())
        }
    });
    if written.is_err() {
        records.truncate(start);
    }
    session.release_large_buffers(KEPT_CAPACITY);
    written.map(|()| Translated::Written)
}

fn end_level(
    route: &[HopRules],
    session: &mut Session,
    records: &mut BytesMut,
) -> Result<bool, TranslateError> {
    if route.len() != session.hops.len() {
        return Err(TranslateError::Internal);
    }
    let Session {
        shared,
        states,
        hops,
        chain,
    } = session;
    let mut written = false;
    for (index, (rules, hop)) in route.iter().zip(&*hops).enumerate() {
        let Some(level_end) = rules.level_end else {
            continue;
        };
        let [out, _] = &mut *chain;
        out.clear();
        level_end(hop, shared, states, Records { buf: out })?;
        if out.is_empty() {
            continue;
        }
        let lane = Lane {
            pass: Pass::SessionDown,
            phase: Phase::Game,
        };
        let ran = run(
            route.iter().zip(&*hops).skip(index + 1),
            shared,
            states,
            lane,
            Ran::Records(Side::First),
            chain,
        )?;
        let Ran::Records(side) = ran else {
            return Err(TranslateError::Internal);
        };
        let ended = buffer(chain, side);
        written |= !ended.is_empty();
        records.extend_from_slice(ended);
    }
    session.release_large_buffers(KEPT_CAPACITY);
    Ok(written)
}

pub fn up(
    route: &[HopRules],
    session: &mut Session,
    frame: &PacketFrame,
    out: &mut Vec<PacketFrame>,
) -> Result<Translated, TranslateError> {
    let phase = session.shared.phase;
    let passage = session
        .shared
        .passage(session.shared.target_up, frame.id, &frame.body)?;
    session.pass(passage);
    let body = Frame {
        id: frame.id,
        body: &frame.body,
    };
    let result = match chain(route, session, Pass::Up, phase, body) {
        Ok(Ran::Frame(Frame { id: target, .. })) if target == frame.id => Ok(Translated::Unchanged),
        Ok(Ran::Frame(Frame { id: target, .. })) => {
            out.push(PacketFrame {
                id: target,
                body: frame.body.clone(),
            });
            Ok(Translated::Written)
        }
        Ok(Ran::Records(side)) => {
            let state = &mut session.shared;
            let mut rest = buffer(&session.chain, side);
            loop {
                match next_record(&mut rest) {
                    Ok(Some(record)) => {
                        let bodies = &mut state.inbound_bodies;
                        bodies.reserve(record.body.len().max(BODY_ARENA));
                        bodies.extend_from_slice(record.body);
                        let body = if bodies.capacity() > KEPT_CAPACITY {
                            mem::take(bodies).freeze()
                        } else {
                            bodies.split().freeze()
                        };
                        out.push(PacketFrame {
                            id: record.id,
                            body,
                        });
                    }
                    Ok(None) => break Ok(Translated::Written),
                    Err(error) => break Err(error),
                }
            }
        }
        Err(error) => Err(error),
    };
    session.release_large_buffers(KEPT_CAPACITY);
    result
}

pub(crate) fn disconnect<'a>(
    state: &'a mut SessionState,
    hops: &[HopContext],
    connection: ConnectionState,
    native: &'a [u8],
) -> &'a [u8] {
    let Ok(Frame { id, body }) = split_id(native) else {
        return native;
    };
    let phase = match connection {
        ConnectionState::Configuration => Phase::Configuration,
        ConnectionState::Game => Phase::Game,
        _ => return native,
    };
    let target = hops
        .iter()
        .try_fold(id, |id, hop| renumber(hop.plans.down(phase), id));
    let Ok(target) = target else {
        return native;
    };
    state.scratch.clear();
    if VarInt(target).encode(&mut state.scratch).is_err() {
        return native;
    }
    state.scratch.extend_from_slice(body);
    &state.scratch
}

fn session_scope(route: &[HopRules], hops: &[HopContext], phase: Phase, id: i32) -> bool {
    let mut id = id;
    for (rules, hop) in route.iter().zip(hops) {
        if (rules.session_scope)(phase, id) {
            return true;
        }
        let Ok(next) = renumber(hop.plans.down(phase), id) else {
            return false;
        };
        id = next;
    }
    false
}

fn chain<'f>(
    route: &[HopRules],
    session: &mut Session,
    pass: Pass,
    phase: Phase,
    frame: Frame<'f>,
) -> Result<Ran<'f>, TranslateError> {
    if route.len() != session.hops.len() {
        return Err(TranslateError::Internal);
    }
    let Session {
        shared,
        states,
        hops,
        chain,
    } = session;
    let steps = route.iter().zip(&*hops);
    let start = Ran::Frame(frame);
    let lane = Lane { pass, phase };
    if pass == Pass::Up {
        run(steps.rev(), shared, states, lane, start, chain)
    } else {
        run(steps, shared, states, lane, start, chain)
    }
}

fn run<'a, 'f>(
    steps: impl Iterator<Item = (&'a HopRules, &'a HopContext)>,
    shared: &mut SessionState,
    states: &mut HopStates,
    lane: Lane,
    start: Ran<'f>,
    buffers: &mut [Vec<u8>; 2],
) -> Result<Ran<'f>, TranslateError> {
    let mut held = start;
    for (rules, hop) in steps {
        held = match held {
            Ran::Frame(frame) => {
                let [out, _] = &mut *buffers;
                out.clear();
                match step(rules, hop, shared, states, lane, frame, out)? {
                    Step::Renumbered(id) => Ran::Frame(Frame { id, ..frame }),
                    Step::Written => Ran::Records(Side::First),
                }
            }
            Ran::Records(side) => {
                let (input, out) = split(buffers, side);
                out.clear();
                let mut rest = input.as_slice();
                while let Some(record) = next_record(&mut rest)? {
                    match step(rules, hop, shared, states, lane, record, out)? {
                        Step::Renumbered(id) => Records { buf: out }.copy(id, record.body)?,
                        Step::Written => {}
                    }
                }
                Ran::Records(side.other())
            }
        };
    }
    Ok(held)
}

fn step(
    rules: &HopRules,
    hop: &HopContext,
    shared: &mut SessionState,
    states: &mut HopStates,
    lane: Lane,
    frame: Frame<'_>,
    out: &mut Vec<u8>,
) -> Result<Step, TranslateError> {
    let Lane { pass, phase } = lane;
    let (stage, plan) = match pass {
        Pass::Down if (rules.session_scope)(phase, frame.id) => {
            return Err(TranslateError::Internal);
        }
        Pass::Down => (rules.down, hop.plans.down(phase)),
        Pass::SessionDown => (rules.down, hop.plans.down(phase)),
        Pass::Up => (rules.up, hop.plans.up(phase)),
    };
    let start = out.len();
    match stage(hop, shared, states, phase, frame, Records { buf: out })? {
        Translated::Written => Ok(Step::Written),
        Translated::Unchanged => {
            out.truncate(start);
            renumber(plan, frame.id).map(Step::Renumbered)
        }
    }
}

impl Side {
    fn other(self) -> Self {
        match self {
            Self::First => Self::Second,
            Self::Second => Self::First,
        }
    }
}

fn buffer(buffers: &[Vec<u8>; 2], side: Side) -> &[u8] {
    let [first, second] = buffers;
    match side {
        Side::First => first,
        Side::Second => second,
    }
}

fn split(buffers: &mut [Vec<u8>; 2], side: Side) -> (&Vec<u8>, &mut Vec<u8>) {
    let [first, second] = buffers;
    match side {
        Side::First => (first, second),
        Side::Second => (second, first),
    }
}
