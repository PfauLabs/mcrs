use alloc::vec::Vec;

use mcrs_minecraft_protocol::bytes::{BufMut, Bytes, BytesMut};
use mcrs_minecraft_protocol::frame::{PacketFrame, Subjects, Translated};
use mcrs_minecraft_protocol::{ConnectionState, Encode, VarInt};
#[cfg(feature = "oldest-777")]
use mcrs_minecraft_protocol_clientbound::packet_ids::v778::play_clientbound;
use mcrs_minecraft_protocol_translation_core::{
    Direction, ENTITY_RECORD, FACT_RECORD, Frame, HopContext, Phase, Plan, Records, SessionState,
    TranslateError, put_record, record_frames, renumber, split_id,
};
#[cfg(feature = "oldest-777")]
use mcrs_minecraft_protocol_translation_rules::{ChunkScratch, level_chunk};

use crate::hop::{RouteStep, step_at};
#[cfg(feature = "oldest-777")]
use crate::route::ChunkRoute;
use crate::route::RouteTable;
use crate::session::{Session, TranslationBuffers};
use crate::states::HopStates;
use crate::stops::Stops;

const BODY_ARENA: usize = 4096;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Pass {
    Down,
    SessionDown,
    Up,
}

impl Pass {
    fn direction(self) -> Direction {
        match self {
            Self::Down | Self::SessionDown => Direction::Down,
            Self::Up => Direction::Up,
        }
    }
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
struct Written {
    side: Side,
    at: usize,
}

#[derive(Clone, Copy)]
enum Ran<'a> {
    Frame(Frame<'a>),
    Records(Written),
}

enum Step {
    Renumbered(i32),
    Written,
}

pub fn down(
    session: &mut Session,
    packet: &[u8],
    records: &mut BytesMut,
    buffers: &mut TranslationBuffers,
) -> Result<Translated, TranslateError> {
    let Frame { id, body } = split_id(packet)?;
    let phase = session.shared.phase;
    let passage = session
        .shared
        .passage(session.table.source_down, id, body)?;
    session.pass(passage);
    let start = records.len();
    let scoped = session
        .table
        .holds_for_writer(phase, id, session.shared.subjects);
    if !scoped {
        if session.shared.subjects == Subjects::Introduced {
            session
                .shared
                .introduce(session.table.source_down, phase, id, body, records)?;
        } else {
            session
                .shared
                .track_entities(session.table.source_down, phase, id, body)?;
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
        let ran = chain(session, buffers, Pass::Down, phase, Frame { id, body });
        ran.and_then(|ran| match ran {
            Ran::Frame(Frame { id: target, .. }) if target == id && records.len() == start => {
                Ok(Translated::Unchanged)
            }
            Ran::Frame(Frame { id: target, .. }) => {
                put_record(records, target, body).map(|()| Translated::Written)
            }
            Ran::Records(ran) => {
                emit(
                    session.table.stops(Direction::Down),
                    phase,
                    ran,
                    buffers,
                    records,
                )?;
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
            .passage(session.table.target_down, id, body)?;
        let start = records.len();
        let ended = if passage.ends_level() {
            end_level(session, records, buffers)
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
    session
        .shared
        .track_entities(session.table.source_down, phase, source, body)?;
    let start = records.len();
    let ran = chain(
        session,
        buffers,
        Pass::SessionDown,
        phase,
        Frame { id: source, body },
    );
    let written = ran.and_then(|ran| match ran {
        Ran::Frame(Frame { id: target, .. }) => put_record(records, target, body),
        Ran::Records(ran) => emit(
            session.table.stops(Direction::Down),
            phase,
            ran,
            buffers,
            records,
        ),
    });
    if written.is_err() {
        records.truncate(start);
    }
    written.map(|()| Translated::Written)
}

fn end_level(
    session: &mut Session,
    records: &mut BytesMut,
    buffers: &mut TranslationBuffers,
) -> Result<bool, TranslateError> {
    let Session {
        shared,
        states,
        table,
    } = session;
    let start = records.len();
    let lane = Lane {
        pass: Pass::SessionDown,
        phase: Phase::Game,
    };
    for (index, RouteStep { rules, hop }) in table.steps().iter().enumerate() {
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
        let written = Written {
            side: Side::First,
            at: index.saturating_add(1),
        };
        let ended = run_records(table, shared, states, lane, written, buffers)?;
        emit(
            table.stops(Direction::Down),
            Phase::Game,
            ended,
            buffers,
            records,
        )?;
    }
    Ok(records.len() > start)
}

pub fn up(
    session: &mut Session,
    frame: &PacketFrame,
    out: &mut Vec<PacketFrame>,
    buffers: &mut TranslationBuffers,
) -> Result<Translated, TranslateError> {
    let phase = session.shared.phase;
    let passage = session
        .shared
        .passage(session.table.target_up, frame.id, &frame.body)?;
    session.pass(passage);
    let body = Frame {
        id: frame.id,
        body: &frame.body,
    };
    match chain(session, buffers, Pass::Up, phase, body)? {
        Ran::Frame(Frame { id: target, .. }) if target == frame.id => Ok(Translated::Unchanged),
        Ran::Frame(Frame { id: target, .. }) => {
            out.push(PacketFrame {
                id: target,
                body: frame.body.clone(),
            });
            Ok(Translated::Written)
        }
        Ran::Records(Written { side, at }) => {
            for record in record_frames(buffer(&buffers.hop_output, side)) {
                let record = record?;
                let id = session
                    .table
                    .stops(Direction::Up)
                    .next(phase, at, record.id)
                    .id;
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
                out.push(PacketFrame { id, body });
            }
            Ok(Translated::Written)
        }
    }
}

pub(crate) fn connection_packet<'a>(
    rebuilt: &'a mut Vec<u8>,
    steps: &[RouteStep],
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
    let target = steps
        .iter()
        .try_fold(id, |id, step| renumber(step.hop.plans.down(phase), id));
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

fn emit(
    stops: &Stops,
    phase: Phase,
    Written { side, at }: Written,
    buffers: &TranslationBuffers,
    records: &mut impl BufMut,
) -> Result<(), TranslateError> {
    record_frames(buffer(&buffers.hop_output, side)).try_for_each(|record| {
        let Frame { id, body } = record?;
        put_record(records, stops.next(phase, at, id).id, body)
    })
}

fn chain<'f>(
    session: &mut Session,
    buffers: &mut TranslationBuffers,
    pass: Pass,
    phase: Phase,
    frame: Frame<'f>,
) -> Result<Ran<'f>, TranslateError> {
    let Session {
        shared,
        states,
        table,
    } = session;
    #[cfg(feature = "oldest-777")]
    if pass == Pass::Down
        && phase == Phase::Game
        && frame.id == play_clientbound::LEVEL_CHUNK_WITH_LIGHT
    {
        return whole_chunk(table, shared, states, frame.body, buffers).map(Ran::Records);
    }
    #[cfg(feature = "oldest-777")]
    if pass != Pass::Up
        && phase == Phase::Game
        && frame.id == play_clientbound::SET_ENTITY_DATA
        && let Some(plan) = table.plain_entity_data(states)
    {
        let [out, _] = &mut buffers.hop_output;
        out.clear();
        let edits = &mut buffers.edits;
        if plan.write(shared, frame.body, &mut Records { buf: out, edits }) {
            return Ok(Ran::Records(Written {
                side: Side::First,
                at: table.steps().len(),
            }));
        }
    }
    let lane = Lane { pass, phase };
    let stops = table.stops(pass.direction());
    let mut held = frame;
    let mut from = 0;
    loop {
        let stop = stops.next(phase, from, held.id);
        held.id = stop.id;
        let Some(step) = step_at(table.steps(), pass.direction(), stop.at) else {
            return Ok(Ran::Frame(held));
        };
        let at = stop.at.saturating_add(1);
        let TranslationBuffers {
            hop_output: [out, _],
            edits,
            rebuilt,
            ..
        } = &mut *buffers;
        out.clear();
        let out = Records { buf: out, edits };
        match (Leg { step, lane }).run(shared, states, held, out, rebuilt)? {
            Step::Renumbered(id) => held.id = id,
            Step::Written => {
                let written = Written {
                    side: Side::First,
                    at,
                };
                return run_records(table, shared, states, lane, written, buffers)
                    .map(Ran::Records);
            }
        }
        from = at;
    }
}

#[cfg(feature = "oldest-777")]
fn whole_chunk(
    table: &RouteTable,
    shared: &mut SessionState,
    states: &mut HopStates,
    body: &[u8],
    buffers: &mut TranslationBuffers,
) -> Result<Written, TranslateError> {
    let ChunkRoute { plan, quarts } = &table.chunk;
    let TranslationBuffers {
        hop_output: [out, entries],
        edits,
        rebuilt,
        biomes,
        ..
    } = buffers;
    out.clear();
    let scratch = ChunkScratch {
        sections: rebuilt,
        entries,
        biomes,
    };
    let mut records = Records { buf: out, edits };
    let session = &*shared;
    let quarts = quarts.map(|walk| {
        move |at, input: &mut &[u8], out: &mut Vec<u8>| walk(session, states, at, input, out)
    });
    let lost = level_chunk(plan, session, body, scratch, &mut records, quarts)?;
    shared.count_degraded(lost);
    Ok(Written {
        side: Side::First,
        at: table.steps().len(),
    })
}

fn run_records(
    table: &RouteTable,
    shared: &mut SessionState,
    states: &mut HopStates,
    lane: Lane,
    written: Written,
    buffers: &mut TranslationBuffers,
) -> Result<Written, TranslateError> {
    let direction = lane.pass.direction();
    let stops = table.stops(direction);
    let TranslationBuffers {
        hop_output,
        edits,
        rebuilt,
        ..
    } = buffers;
    let mut held = written;
    loop {
        let (input, out) = split(hop_output, held.side);
        let mut next = table.steps().len();
        for record in record_frames(input) {
            next = next.min(stops.next(lane.phase, held.at, record?.id).at);
        }
        let Some(step) = step_at(table.steps(), direction, next) else {
            return Ok(held);
        };
        out.clear();
        for record in record_frames(input) {
            let Frame { id, body } = record?;
            let id = (held.at..next).try_fold(id, |id, at| {
                let passed = step_at(table.steps(), direction, at);
                let hop = &passed.ok_or(TranslateError::Internal)?.hop;
                renumber(lane.plan(hop), id)
            })?;
            let records = Records { buf: out, edits };
            let leg = Leg { step, lane };
            match leg.run(shared, states, Frame { id, body }, records, rebuilt)? {
                Step::Renumbered(id) => put_record(out, id, body)?,
                Step::Written => {}
            }
        }
        held = Written {
            side: held.side.other(),
            at: next.saturating_add(1),
        };
    }
}

impl Lane {
    fn plan(self, hop: &HopContext) -> Option<Plan> {
        match self.pass.direction() {
            Direction::Down => hop.plans.down(self.phase),
            Direction::Up => hop.plans.up(self.phase),
        }
    }
}

#[derive(Clone, Copy)]
struct Leg<'a> {
    step: &'a RouteStep,
    lane: Lane,
}

impl Leg<'_> {
    fn run(
        self,
        shared: &mut SessionState,
        states: &mut HopStates,
        frame: Frame<'_>,
        out: Records<'_>,
        rebuilt: &mut Vec<u8>,
    ) -> Result<Step, TranslateError> {
        let RouteStep { rules, hop } = self.step;
        let Lane { pass, phase } = self.lane;
        if pass == Pass::Down && (rules.session_scope)(phase, frame.id, shared.subjects) {
            return Err(TranslateError::Internal);
        }
        let stage = match pass.direction() {
            Direction::Down => rules.down,
            Direction::Up => rules.up,
        };
        let Records { buf, edits } = out;
        let start = buf.len();
        let records = Records { buf, edits };
        match stage(hop, shared, states, phase, frame, records, rebuilt)? {
            Translated::Written => Ok(Step::Written),
            Translated::Unchanged => {
                buf.truncate(start);
                renumber(self.lane.plan(hop), frame.id).map(Step::Renumbered)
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
