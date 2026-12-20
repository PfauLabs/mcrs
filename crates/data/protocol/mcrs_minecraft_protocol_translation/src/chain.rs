use alloc::vec::Vec;

use mcrs_minecraft_protocol::bytes::BytesMut;
use mcrs_minecraft_protocol::frame::{PacketFrame, Translated};
use mcrs_minecraft_protocol::{ConnectionState, Decode, Encode, EndpointProfile, VarInt};
use mcrs_minecraft_protocol_translation_core::{
    FACT_RECORD, Frame, HopContext, MALFORMED, Phase, Plan, Records, SessionState, TranslateError,
    next_record, put_record, split_id,
};

use crate::session::Session;

const BODY_ARENA: usize = 4096;

pub type Stage = fn(
    &HopContext,
    &mut Session,
    Phase,
    Frame<'_>,
    Records<'_>,
) -> Result<Translated, TranslateError>;

pub type LevelEnd = fn(&HopContext, &mut Session, Records<'_>) -> Result<(), TranslateError>;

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
enum Side {
    First,
    Second,
}

#[derive(Clone, Copy)]
enum Ran {
    Frame(i32),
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
    let state = &mut session.shared;
    let phase = state.phase;
    state.phase = state.source_down.next(phase, id);
    if state.source_down.is_login(phase, id) {
        state.player = Some(i32::decode(&mut &*body).map_err(|_| MALFORMED)?);
    }
    let start = records.len();
    let written = if session_scope(route, &state.hops, phase, id) {
        (-1i32)
            .checked_sub(id)
            .filter(|mark| *mark != FACT_RECORD)
            .ok_or(TranslateError::Internal)
            .and_then(|mark| put_record(records, mark, body))
            .map(|()| Translated::Written)
    } else {
        let ran = chain(route, session, Pass::Down, phase, Frame { id, body });
        ran.and_then(|ran| match ran {
            Ran::Frame(target) if target == id => Ok(Translated::Unchanged),
            Ran::Frame(target) => put_record(records, target, body).map(|()| Translated::Written),
            Ran::Records(side) => {
                records.extend_from_slice(buffer(&session.shared.chain, side));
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
        let next = session.shared.target_down.next(phase, id);
        let leaves = phase == Phase::Game && next == Phase::Configuration;
        let login = session.shared.target_down.is_login(phase, id);
        let player = login
            .then(|| i32::decode(&mut &*body).map_err(|_| MALFORMED))
            .transpose()?;
        let start = records.len();
        let ended = if leaves || login {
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
        let state = &mut session.shared;
        state.phase = next;
        if leaves {
            state.leave_game();
            session.states.leave_game();
        }
        if player.is_some() {
            state.player = player;
        }
        return Ok(if ended {
            Translated::Written
        } else {
            Translated::Unchanged
        });
    }
    let source = (-1i32).checked_sub(id).ok_or(TranslateError::Internal)?;
    let start = records.len();
    let ran = chain(
        route,
        session,
        Pass::SessionDown,
        phase,
        Frame { id: source, body },
    );
    let written = ran.and_then(|ran| match ran {
        Ran::Frame(target) => put_record(records, target, body),
        Ran::Records(side) => {
            records.extend_from_slice(buffer(&session.shared.chain, side));
            Ok(())
        }
    });
    if written.is_err() {
        records.truncate(start);
    }
    written.map(|()| Translated::Written)
}

fn end_level(
    route: &[HopRules],
    session: &mut Session,
    records: &mut BytesMut,
) -> Result<bool, TranslateError> {
    if route.len() != session.shared.hops.len() {
        return Err(TranslateError::Internal);
    }
    let hops = core::mem::take(&mut session.shared.hops);
    let mut buffers = core::mem::take(&mut session.shared.chain);
    let ended = end_level_records(route, &hops, session, &mut buffers, records);
    session.shared.hops = hops;
    session.shared.chain = buffers;
    ended
}

fn end_level_records(
    route: &[HopRules],
    hops: &[HopContext],
    session: &mut Session,
    buffers: &mut [Vec<u8>; 2],
    records: &mut BytesMut,
) -> Result<bool, TranslateError> {
    let mut written = false;
    for (index, (rules, hop)) in route.iter().zip(hops).enumerate() {
        let Some(level_end) = rules.level_end else {
            continue;
        };
        let [out, _] = &mut *buffers;
        out.clear();
        level_end(hop, session, Records { buf: out })?;
        if out.is_empty() {
            continue;
        }
        let rest = route.get(index + 1..).ok_or(TranslateError::Internal)?;
        let rest_hops = hops.get(index + 1..).ok_or(TranslateError::Internal)?;
        let ran = run(
            rest.iter().zip(rest_hops),
            session,
            Pass::SessionDown,
            Phase::Game,
            Ran::Records(Side::First),
            &[],
            buffers,
        )?;
        let Ran::Records(side) = ran else {
            return Err(TranslateError::Internal);
        };
        let ended = buffer(buffers, side);
        written |= !ended.is_empty();
        records.extend_from_slice(ended);
    }
    Ok(written)
}

pub fn up(
    route: &[HopRules],
    session: &mut Session,
    frame: &PacketFrame,
    out: &mut Vec<PacketFrame>,
) -> Result<Translated, TranslateError> {
    let state = &mut session.shared;
    let phase = state.phase;
    state.phase = state.target_up.next(phase, frame.id);
    let body = Frame {
        id: frame.id,
        body: &frame.body,
    };
    match chain(route, session, Pass::Up, phase, body)? {
        Ran::Frame(target) if target == frame.id => Ok(Translated::Unchanged),
        Ran::Frame(target) => {
            out.push(PacketFrame {
                id: target,
                body: frame.body.clone(),
            });
            Ok(Translated::Written)
        }
        Ran::Records(side) => {
            let state = &mut session.shared;
            let mut rest = buffer(&state.chain, side);
            while let Some(record) = next_record(&mut rest)? {
                let bodies = &mut state.inbound_bodies;
                bodies.reserve(record.body.len().max(BODY_ARENA));
                bodies.extend_from_slice(record.body);
                out.push(PacketFrame {
                    id: record.id,
                    body: bodies.split().freeze(),
                });
            }
            Ok(Translated::Written)
        }
    }
}

pub(crate) fn disconnect<'a>(
    state: &'a mut SessionState,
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
    let target = state
        .hops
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

fn chain(
    route: &[HopRules],
    session: &mut Session,
    pass: Pass,
    phase: Phase,
    frame: Frame<'_>,
) -> Result<Ran, TranslateError> {
    if route.len() != session.shared.hops.len() {
        return Err(TranslateError::Internal);
    }
    let hops = core::mem::take(&mut session.shared.hops);
    let mut buffers = core::mem::take(&mut session.shared.chain);
    let steps = route.iter().zip(&hops);
    let ran = if pass == Pass::Up {
        run(
            steps.rev(),
            session,
            pass,
            phase,
            Ran::Frame(frame.id),
            frame.body,
            &mut buffers,
        )
    } else {
        run(
            steps,
            session,
            pass,
            phase,
            Ran::Frame(frame.id),
            frame.body,
            &mut buffers,
        )
    };
    session.shared.hops = hops;
    session.shared.chain = buffers;
    ran
}

fn run<'a>(
    steps: impl Iterator<Item = (&'a HopRules, &'a HopContext)>,
    session: &mut Session,
    pass: Pass,
    phase: Phase,
    start: Ran,
    body: &[u8],
    buffers: &mut [Vec<u8>; 2],
) -> Result<Ran, TranslateError> {
    let mut held = start;
    for (rules, hop) in steps {
        held = match held {
            Ran::Frame(id) => {
                let [out, _] = &mut *buffers;
                out.clear();
                let frame = Frame { id, body };
                match step(rules, hop, session, pass, phase, frame, out)? {
                    Step::Renumbered(id) => Ran::Frame(id),
                    Step::Written => Ran::Records(Side::First),
                }
            }
            Ran::Records(side) => {
                let (input, out) = split(buffers, side);
                out.clear();
                let mut rest = input.as_slice();
                while let Some(record) = next_record(&mut rest)? {
                    match step(rules, hop, session, pass, phase, record, out)? {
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
    session: &mut Session,
    pass: Pass,
    phase: Phase,
    frame: Frame<'_>,
    out: &mut Vec<u8>,
) -> Result<Step, TranslateError> {
    let (stage, plan) = match pass {
        Pass::Down if (rules.session_scope)(phase, frame.id) => {
            return Err(TranslateError::Internal);
        }
        Pass::Down => (rules.down, hop.plans.down(phase)),
        Pass::SessionDown => (rules.down, hop.plans.down(phase)),
        Pass::Up => (rules.up, hop.plans.up(phase)),
    };
    let start = out.len();
    match stage(hop, session, phase, frame, Records { buf: out })? {
        Translated::Written => Ok(Step::Written),
        Translated::Unchanged => {
            out.truncate(start);
            renumber(plan, frame.id).map(Step::Renumbered)
        }
    }
}

fn renumber(plan: Option<Plan>, id: i32) -> Result<i32, TranslateError> {
    plan.map_or(Ok(id), |plan| plan.renumber(id))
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
