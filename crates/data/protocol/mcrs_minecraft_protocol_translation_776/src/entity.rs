use mcrs_minecraft_protocol::VarInt;

use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_shape::SHAPES_777;
use mcrs_minecraft_protocol::{Decode, VarLong};
use mcrs_minecraft_protocol_translation_core::ids::v776::play_clientbound as target;
use mcrs_minecraft_protocol_translation_core::{
    Cursor, HopContext, Hovers, MALFORMED, Records, Remaps, SessionState, TranslateError,
    read_array, read_var_int, take,
};

use crate::body::HOVERS;
use crate::particle::particle;
use crate::registry_ids::v776::entity_type as older;
use crate::registry_ids::v777::data_component_type::PROFILE;
use crate::registry_ids::v777::entity_type as newer;
use crate::stack;
use crate::stack::Stacks;

const ENTITY_DATA_END: u8 = 0xFF;
const DYE_COLOUR_SERIALIZER: i32 = 43;
const FLOAT_SERIALIZER: i32 = 3;
const BOOL_SERIALIZER: i32 = 8;
const CUSHION_WIDTH_INDEX: u8 = 8;
const CUSHION_HEIGHT_INDEX: u8 = 9;
const CUSHION_RESPONSE_INDEX: u8 = 10;
const CUSHION_WIDTH: f32 = 1.0;
const CUSHION_HEIGHT: f32 = 0.25;
const POSITION: usize = 24;
const STEP_ON_GROUND: i32 = 1;

#[derive(Clone, Copy)]
pub(crate) enum Move {
    Pos,
    PosRot,
    Rot,
}

pub(crate) fn position_sync(
    session: &mut SessionState,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<bool, TranslateError> {
    let mut input = body;
    let entity = read_var_int(&mut input)?;
    let position = match read_var_int(&mut input)? {
        0 => Some(read_array::<POSITION>(&mut input)?),
        1 => {
            let steps = read_var_int(&mut input)?;
            let mut last = None;
            for _ in 0..steps {
                last = Some(read_array::<POSITION>(&mut input)?);
                read_var_int(&mut input)?;
            }
            last
        }
        _ => return Err(MALFORMED),
    };
    let Some(position) = position else {
        session.count_drop();
        return Ok(true);
    };
    out.packet(target::ENTITY_POSITION_SYNC, |buf| {
        buf.put_encoded(&VarInt(entity))?;
        buf.put(&position)?;
        buf.put(&[0; POSITION])?;
        buf.put(take(&mut input, 9)?)?;
        if !input.is_empty() {
            return Err(MALFORMED);
        }
        Ok(())
    })?;
    Ok(true)
}

pub(crate) fn relative_move(
    kind: Move,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<bool, TranslateError> {
    let mut input = body;
    let entity = read_var_int(&mut input)?;
    match kind {
        Move::Rot => {
            let [on_ground] = read_array(&mut input)?;
            let angles = read_array::<2>(&mut input)?;
            out.packet(target::MOVE_ENTITY_ROT, |buf| {
                buf.put_encoded(&VarInt(entity))?;
                buf.put(&angles)?;
                buf.put(&[on_ground])?;
                Ok(())
            })?;
        }
        Move::Pos | Move::PosRot => {
            let properties = read_var_int(&mut input)?;
            let on_ground = u8::from(properties & STEP_ON_GROUND != 0);
            let steps = u32::try_from(properties >> 1).map_err(|_| MALFORMED)?;
            let mut ahead = input;
            for _ in 0..steps.max(1) {
                step(&mut ahead, steps)?;
            }
            let angles = match kind {
                Move::PosRot => Some(read_array::<2>(&mut ahead)?),
                _ => None,
            };
            if !ahead.is_empty() {
                return Err(MALFORMED);
            }
            let mut sum = [0i32; 3];
            let mut pending = false;
            for _ in 0..steps.max(1) {
                let delta = step(&mut input, steps)?;
                let mut next = sum;
                for (axis, change) in next.iter_mut().zip(delta) {
                    *axis += i32::from(change);
                }
                if pending && next.iter().any(|value| i16::try_from(*value).is_err()) {
                    shift(out, entity, sum, None, 0)?;
                    sum = delta.map(i32::from);
                } else {
                    sum = next;
                }
                pending = true;
            }
            shift(out, entity, sum, angles, on_ground)?;
        }
    }
    Ok(true)
}

fn step(input: &mut &[u8], steps: u32) -> Result<[i16; 3], TranslateError> {
    if steps > 0 {
        read_var_int(input)?;
    }
    let x = i16::from_be_bytes(read_array(input)?);
    let y = i16::from_be_bytes(read_array(input)?);
    let z = i16::from_be_bytes(read_array(input)?);
    Ok([x, y, z])
}

fn shift(
    out: &mut Records<'_>,
    entity: i32,
    sum: [i32; 3],
    angles: Option<[u8; 2]>,
    on_ground: u8,
) -> Result<(), TranslateError> {
    let id = if angles.is_some() {
        target::MOVE_ENTITY_POS_ROT
    } else {
        target::MOVE_ENTITY_POS
    };
    out.packet(id, |buf| {
        buf.put_encoded(&VarInt(entity))?;
        for axis in sum {
            let axis = i16::try_from(axis).map_err(|_| TranslateError::Internal)?;
            buf.put(&axis.to_be_bytes())?;
        }
        if let Some(angles) = angles {
            buf.put(&angles)?;
        }
        buf.put(&[on_ground])?;
        Ok(())
    })
}

pub(crate) fn add_entity(
    down: &Remaps,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<bool, TranslateError> {
    let mut entity = 0;
    out.rewrite(target::ADD_ENTITY, body, |c| {
        entity = c.var_int()?;
        c.bytes(16)?;
        let at = c.at();
        let kind = u32::try_from(c.var_int()?).map_err(|_| MALFORMED)?;
        let mapped = if kind == newer::CUSHION {
            i32::try_from(older::INTERACTION).map_err(|_| TranslateError::Internal)?
        } else {
            down.entity_type.wire(kind)?
        };
        c.cut(at)?;
        c.put_encoded(&VarInt(mapped))?;
        c.bytes(POSITION)?;
        let [low] = c.array()?;
        if low != 0 {
            c.bytes(5)?;
            if low & 4 != 0 {
                c.var_int()?;
            }
        }
        c.bytes(3)?;
        if kind == newer::FALLING_BLOCK {
            c.map_var_int(&down.block_state)?;
        }
        Ok(())
    })?;
    if is_cushion(body)? {
        out.packet(target::SET_ENTITY_DATA, |buf| {
            buf.put_encoded(&VarInt(entity))?;
            cushion_value(
                buf,
                CUSHION_WIDTH_INDEX,
                FLOAT_SERIALIZER,
                &CUSHION_WIDTH.to_be_bytes(),
            )?;
            cushion_value(
                buf,
                CUSHION_HEIGHT_INDEX,
                FLOAT_SERIALIZER,
                &CUSHION_HEIGHT.to_be_bytes(),
            )?;
            cushion_value(buf, CUSHION_RESPONSE_INDEX, BOOL_SERIALIZER, &[1])?;
            buf.put(&[ENTITY_DATA_END])?;
            Ok(())
        })?;
    }
    Ok(true)
}

fn is_cushion(body: &[u8]) -> Result<bool, TranslateError> {
    let mut input = body;
    read_var_int(&mut input)?;
    take(&mut input, 16)?;
    Ok(read_var_int(&mut input)? == i32::try_from(newer::CUSHION).map_err(|_| MALFORMED)?)
}

fn cushion_value(
    buf: &mut Cursor<'_, '_>,
    index: u8,
    serializer: i32,
    value: &[u8],
) -> Result<(), TranslateError> {
    buf.put(&[index])?;
    buf.put_encoded(&VarInt(serializer))?;
    buf.put(value)?;
    Ok(())
}

pub(crate) fn entity_data(
    hop: &HopContext,
    session: &mut SessionState,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<bool, TranslateError> {
    let start = out.buf.len();
    let mut dropped = false;
    let mut degraded = 0u64;
    let mut stacks = Stacks::new(&hop.down, &[], &mut degraded);
    out.rewrite(target::SET_ENTITY_DATA, body, |c| {
        c.var_int()?;
        let mut kept = 0usize;
        let mut seen = 0usize;
        loop {
            let at = c.at();
            let [index] = c.array()?;
            if index == ENTITY_DATA_END {
                break;
            }
            seen = seen.saturating_add(1);
            if let Some(lost) = entity_data_value(&mut stacks, c)? {
                stacks.count_drops(lost);
                kept = kept.saturating_add(1);
            } else {
                c.cut(at)?;
            }
        }
        dropped = seen > 0 && kept == 0;
        Ok(())
    })?;
    if dropped {
        out.buf.truncate(start);
        session.count_drop();
    } else {
        session.count_degraded(degraded);
    }
    Ok(true)
}

fn entity_data_value(
    stacks: &mut Stacks<'_>,
    c: &mut Cursor<'_, '_>,
) -> Result<Option<u64>, TranslateError> {
    let down = stacks.remaps();
    let serializer = c.var_int()?;
    if serializer == DYE_COLOUR_SERIALIZER {
        c.var_int()?;
        return Ok(None);
    }
    entity_value(c, serializer, &HOVERS, |c, value| match value {
        IdValue::Stack => stack::down(stacks, c),
        IdValue::Profile => {
            let mut rest = c.rest();
            SHAPES_777
                .check(ComponentType(PROFILE), &mut rest, 0)
                .map_err(|_| MALFORMED)?;
            c.seek(rest)
        }
        IdValue::BlockState => c.map_var_int(&down.block_state).map(drop),
        IdValue::OptionalBlockState => {
            let at = c.at();
            let state = u32::try_from(c.var_int()?).map_err(|_| MALFORMED)?;
            let mapped = if state == 0 {
                0
            } else {
                down.block_state.wire(state)?
            };
            c.cut(at)?;
            c.put_encoded(&VarInt(mapped))
        }
        IdValue::Particle => particle(stacks, c),
    })
    .map(Some)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IdValue {
    Stack,
    Profile,
    BlockState,
    OptionalBlockState,
    Particle,
}

#[derive(Clone, Copy)]
enum Value {
    Fixed(usize),
    OptionalFixed(usize),
    VarInt,
    VarInts(usize),
    VarLong,
    String,
    Text,
    OptionalText,
    Particles,
    OptionalGlobalPos,
    Id(IdValue),
}

static ENTITY_DATA_SERIALIZERS: [Value; 43] = [
    Value::Fixed(1),
    Value::VarInt,
    Value::VarLong,
    Value::Fixed(4),
    Value::String,
    Value::Text,
    Value::OptionalText,
    Value::Id(IdValue::Stack),
    Value::Fixed(1),
    Value::Fixed(12),
    Value::Fixed(8),
    Value::OptionalFixed(8),
    Value::VarInt,
    Value::OptionalFixed(16),
    Value::Id(IdValue::BlockState),
    Value::Id(IdValue::OptionalBlockState),
    Value::Id(IdValue::Particle),
    Value::Particles,
    Value::VarInts(3),
    Value::VarInt,
    Value::VarInt,
    Value::VarInt,
    Value::VarInt,
    Value::VarInt,
    Value::VarInt,
    Value::VarInt,
    Value::VarInt,
    Value::VarInt,
    Value::VarInt,
    Value::VarInt,
    Value::VarInt,
    Value::VarInt,
    Value::VarInt,
    Value::OptionalGlobalPos,
    Value::VarInt,
    Value::VarInt,
    Value::VarInt,
    Value::VarInt,
    Value::VarInt,
    Value::Fixed(12),
    Value::Fixed(16),
    Value::Id(IdValue::Profile),
    Value::VarInt,
];

pub fn entity_value<'a, 'o>(
    c: &mut Cursor<'a, 'o>,
    serializer: i32,
    hovers: &Hovers,
    mut ids: impl FnMut(&mut Cursor<'a, 'o>, IdValue) -> Result<(), TranslateError>,
) -> Result<u64, TranslateError> {
    let value = usize::try_from(serializer)
        .ok()
        .and_then(|index| ENTITY_DATA_SERIALIZERS.get(index))
        .ok_or(MALFORMED)?;
    match *value {
        Value::Fixed(len) => c.bytes(len).map(drop),
        Value::OptionalFixed(len) => {
            if c.array::<1>()? != [0] {
                c.bytes(len)?;
            }
            Ok(())
        }
        Value::VarInt => c.var_int().map(drop),
        Value::VarInts(count) => (0..count).try_for_each(|_| c.var_int().map(drop)),
        Value::VarLong => {
            let mut rest = c.rest();
            VarLong::decode(&mut rest).map_err(|_| MALFORMED)?;
            c.seek(rest)
        }
        Value::String => c.string().map(drop),
        Value::Text => return hovers.text(c),
        Value::OptionalText => return hovers.optional_text(c),
        Value::Particles => {
            let count = c.var_int()?;
            (0..count).try_for_each(|_| ids(c, IdValue::Particle))
        }
        Value::OptionalGlobalPos => {
            if c.array::<1>()? != [0] {
                c.string()?;
                c.bytes(8)?;
            }
            Ok(())
        }
        Value::Id(id) => ids(c, id),
    }
    .map(|()| 0)
}
