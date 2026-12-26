use alloc::vec::Vec;
use core::mem;

use mcrs_minecraft_protocol::bytes::{Bytes, BytesMut};
use mcrs_minecraft_protocol::frame::{PacketFrame, Subjects, Translated};
use mcrs_minecraft_protocol::{ConnectionState, Encode, EndpointProfile, PacketSide, VarInt};
use mcrs_minecraft_protocol_translation_core::{
    Domain, DownScope, ENTITY_RECORD, FACT_RECORD, Frame, HopContext, Phase, Records, Schema,
    SessionState, Transitions, TranslateError, put_record, record_frames, renumber, split_id,
};

use crate::introduction::Introduction;
use crate::session::{HopStates, PlayScopes, Session, TranslationBuffers};

const BODY_ARENA: usize = 4096;

pub type Stage = fn(
    &HopContext,
    &mut SessionState,
    &mut HopStates,
    Phase,
    Frame<'_>,
    Records<'_>,
    &mut Vec<u8>,
) -> Result<Translated, TranslateError>;

pub type LevelEnd = fn(
    &HopContext,
    &mut SessionState,
    &mut HopStates,
    Records<'_>,
    &mut Vec<u8>,
) -> Result<(), TranslateError>;

pub type PlayScope = fn(&HopContext, i32, Subjects, &mut Vec<i32>) -> DownScope;

#[derive(Clone, Copy, Debug)]
pub struct HopRules {
    pub profile: fn() -> Option<&'static EndpointProfile>,
    pub down: Stage,
    pub up: Stage,
    pub session_scope: fn(Phase, i32, Subjects) -> bool,
    pub play_scope: PlayScope,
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
    buffers: &mut TranslationBuffers,
) -> Result<Translated, TranslateError> {
    let Frame { id, body } = split_id(packet)?;
    let phase = session.shared.phase;
    let passage = session
        .shared
        .passage(session.shared.source_down, id, body)?;
    session.pass(passage);
    let start = records.len();
    let scoped = session_scope(route, session, phase, id);
    if !scoped {
        if session.shared.subjects == Subjects::Introduced {
            session.shared.introduce(phase, id, body, records)?;
        } else {
            session.shared.track_entities(phase, id, body)?;
        }
    }
    let written = if scoped {
        (-1i32)
            .checked_sub(id)
            .filter(|mark| *mark > ENTITY_RECORD)
            .ok_or(TranslateError::Internal)
            .and_then(|mark| put_record(records, mark, body))
            .map(|()| Translated::Written)
    } else {
        let ran = chain(
            route,
            session,
            buffers,
            Pass::Down,
            phase,
            Frame { id, body },
        );
        ran.and_then(|ran| match ran {
            Ran::Frame(Frame { id: target, .. }) if target == id && records.len() == start => {
                Ok(Translated::Unchanged)
            }
            Ran::Frame(Frame { id: target, .. }) => {
                put_record(records, target, body).map(|()| Translated::Written)
            }
            Ran::Records(side) => {
                records.extend_from_slice(buffer(&buffers.hop_output, side));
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
    if state.registries.writer.is_published() {
        return Ok(written);
    }
    if written == Translated::Unchanged {
        put_record(records, id, body)?;
    }
    state.registries.writer.publish(records)?;
    Ok(Translated::Written)
}

pub fn session_down(
    route: &[HopRules],
    session: &mut Session,
    packet: &[u8],
    records: &mut BytesMut,
    buffers: &mut TranslationBuffers,
) -> Result<Translated, TranslateError> {
    let Frame { id, body } = split_id(packet)?;
    if id == FACT_RECORD {
        session.shared.registries.writer.read(body)?;
        return Ok(Translated::Written);
    }
    if id == ENTITY_RECORD {
        session.shared.track_entity(body)?;
        return Ok(Translated::Written);
    }
    let phase = session.shared.phase;
    if id >= 0 {
        let passage = session
            .shared
            .passage(session.shared.target_down, id, body)?;
        let start = records.len();
        let ended = if passage.ends_level() {
            end_level(route, session, records, buffers)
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
        buffers,
        Pass::SessionDown,
        phase,
        Frame { id: source, body },
    );
    let written = ran.and_then(|ran| match ran {
        Ran::Frame(Frame { id: target, .. }) => put_record(records, target, body),
        Ran::Records(side) => {
            records.extend_from_slice(buffer(&buffers.hop_output, side));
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
    buffers: &mut TranslationBuffers,
) -> Result<bool, TranslateError> {
    if route.len() != session.table.hops.len() {
        return Err(TranslateError::Internal);
    }
    let Session {
        shared,
        states,
        table,
    } = session;
    let mut written = false;
    for (index, (rules, hop)) in route.iter().zip(&table.hops).enumerate() {
        let Some(level_end) = rules.level_end else {
            continue;
        };
        let TranslationBuffers {
            hop_output: [out, _],
            edits,
            rebuilt,
            ..
        } = &mut *buffers;
        out.clear();
        level_end(hop, shared, states, Records { buf: out, edits }, rebuilt)?;
        if out.is_empty() {
            continue;
        }
        let lane = Lane {
            pass: Pass::SessionDown,
            phase: Phase::Game,
        };
        let ran = run(
            route.iter().zip(&table.hops).skip(index + 1),
            shared,
            states,
            lane,
            Ran::Records(Side::First),
            buffers,
        )?;
        let Ran::Records(side) = ran else {
            return Err(TranslateError::Internal);
        };
        let ended = buffer(&buffers.hop_output, side);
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
    buffers: &mut TranslationBuffers,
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
    match chain(route, session, buffers, Pass::Up, phase, body)? {
        Ran::Frame(Frame { id: target, .. }) if target == frame.id => Ok(Translated::Unchanged),
        Ran::Frame(Frame { id: target, .. }) => {
            out.push(PacketFrame {
                id: target,
                body: frame.body.clone(),
            });
            Ok(Translated::Written)
        }
        Ran::Records(side) => {
            for record in record_frames(buffer(&buffers.hop_output, side)) {
                let record = record?;
                let body = if record.body.len() > BODY_ARENA {
                    Bytes::copy_from_slice(record.body)
                } else {
                    let bodies = &mut buffers.inbound_bodies;
                    if bodies.capacity() < record.body.len() {
                        bodies.reserve(BODY_ARENA);
                    }
                    bodies.extend_from_slice(record.body);
                    bodies.split().freeze()
                };
                out.push(PacketFrame {
                    id: record.id,
                    body,
                });
            }
            Ok(Translated::Written)
        }
    }
}

pub(crate) fn connection_packet<'a>(
    rebuilt: &'a mut Vec<u8>,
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
    rebuilt.clear();
    if VarInt(target).encode(&mut *rebuilt).is_err() {
        return native;
    }
    rebuilt.extend_from_slice(body);
    rebuilt
}

fn session_scope(route: &[HopRules], session: &Session, phase: Phase, id: i32) -> bool {
    let mut id = id;
    for (rules, hop) in route.iter().zip(&session.table.hops) {
        if (rules.session_scope)(phase, id, session.shared.subjects) {
            return true;
        }
        let Ok(next) = renumber(hop.plans.down(phase), id) else {
            return false;
        };
        id = next;
    }
    false
}

pub(crate) fn shares_introductions(play_scopes: &[PlayScopes]) -> bool {
    Introduction::packets().all(|id| {
        let row = usize::try_from(id).ok();
        let scopes = row.and_then(|row| play_scopes.get(row));
        scopes.is_some_and(|scopes| scopes.introduced == DownScope::Version)
    })
}

pub(crate) fn play_scopes(
    route: &[HopRules],
    hops: &[HopContext],
    source: Transitions,
) -> Vec<PlayScopes> {
    let domain = Domain::Packets(ConnectionState::Game, PacketSide::Clientbound);
    let count = Schema::native().domain_len(domain).unwrap_or_default();
    let mut ids = Vec::new();
    let mut written = Vec::new();
    let mut scope_of = |native: i32, subjects: Subjects| {
        ids.clear();
        ids.push(native);
        let mut scope = if source.changes_play(native, subjects) {
            DownScope::Queue
        } else {
            DownScope::Version
        };
        for (rules, hop) in route.iter().zip(hops) {
            written.clear();
            for &id in &ids {
                match (rules.play_scope)(hop, id, subjects, &mut written) {
                    DownScope::Version => {}
                    DownScope::Queue => scope = DownScope::Queue,
                    DownScope::Writer => return DownScope::Writer,
                }
            }
            mem::swap(&mut ids, &mut written);
        }
        scope
    };
    (0..count)
        .filter_map(|native| i32::try_from(native).ok())
        .map(|native| PlayScopes {
            any: scope_of(native, Subjects::Any),
            players: scope_of(native, Subjects::Players),
            introduced: scope_of(native, Subjects::Introduced),
        })
        .collect()
}

fn chain<'f>(
    route: &[HopRules],
    session: &mut Session,
    buffers: &mut TranslationBuffers,
    pass: Pass,
    phase: Phase,
    frame: Frame<'f>,
) -> Result<Ran<'f>, TranslateError> {
    if route.len() != session.table.hops.len() {
        return Err(TranslateError::Internal);
    }
    let Session {
        shared,
        states,
        table,
    } = session;
    let steps = route.iter().zip(&table.hops);
    let start = Ran::Frame(frame);
    let lane = Lane { pass, phase };
    if pass == Pass::Up {
        run(steps.rev(), shared, states, lane, start, buffers)
    } else {
        run(steps, shared, states, lane, start, buffers)
    }
}

fn run<'a, 'f>(
    steps: impl Iterator<Item = (&'a HopRules, &'a HopContext)>,
    shared: &mut SessionState,
    states: &mut HopStates,
    lane: Lane,
    start: Ran<'f>,
    buffers: &mut TranslationBuffers,
) -> Result<Ran<'f>, TranslateError> {
    let TranslationBuffers {
        hop_output,
        edits,
        rebuilt,
        ..
    } = buffers;
    let mut held = start;
    for (rules, hop) in steps {
        let leg = Leg { rules, hop, lane };
        held = match held {
            Ran::Frame(frame) => {
                let [out, _] = &mut *hop_output;
                out.clear();
                let out = Records { buf: out, edits };
                match leg.step(shared, states, frame, out, rebuilt)? {
                    Step::Renumbered(id) => Ran::Frame(Frame { id, ..frame }),
                    Step::Written => Ran::Records(Side::First),
                }
            }
            Ran::Records(side) => {
                let (input, out) = split(hop_output, side);
                out.clear();
                for record in record_frames(input) {
                    let record = record?;
                    let records = Records { buf: out, edits };
                    match leg.step(shared, states, record, records, rebuilt)? {
                        Step::Renumbered(id) => put_record(out, id, record.body)?,
                        Step::Written => {}
                    }
                }
                Ran::Records(side.other())
            }
        };
    }
    Ok(held)
}

#[derive(Clone, Copy)]
struct Leg<'a> {
    rules: &'a HopRules,
    hop: &'a HopContext,
    lane: Lane,
}

impl Leg<'_> {
    fn step(
        self,
        shared: &mut SessionState,
        states: &mut HopStates,
        frame: Frame<'_>,
        out: Records<'_>,
        rebuilt: &mut Vec<u8>,
    ) -> Result<Step, TranslateError> {
        let Self {
            rules,
            hop,
            lane: Lane { pass, phase },
        } = self;
        let (stage, plan) = match pass {
            Pass::Down if (rules.session_scope)(phase, frame.id, shared.subjects) => {
                return Err(TranslateError::Internal);
            }
            Pass::Down | Pass::SessionDown => (rules.down, hop.plans.down(phase)),
            Pass::Up => (rules.up, hop.plans.up(phase)),
        };
        let Records { buf, edits } = out;
        let start = buf.len();
        let records = Records { buf, edits };
        match stage(hop, shared, states, phase, frame, records, rebuilt)? {
            Translated::Written => Ok(Step::Written),
            Translated::Unchanged => {
                buf.truncate(start);
                renumber(plan, frame.id).map(Step::Renumbered)
            }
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
