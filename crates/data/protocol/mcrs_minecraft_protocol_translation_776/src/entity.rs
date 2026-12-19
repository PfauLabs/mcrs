use mcrs_minecraft_protocol::RawBytes;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol::nbt::WireNbt;

use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_shape::SHAPES_777;
use mcrs_minecraft_protocol::{Decode, VarLong};
use mcrs_minecraft_protocol_translation_core::ids::v776::play_clientbound as target;
use mcrs_minecraft_protocol_translation_core::{
    Cursor, Editor, Edits, HopContext, Hovers, MALFORMED, Records, Remaps, SessionState,
    TranslateError, read_array, read_var_int, take,
};

use crate::body::HOVERS;
use crate::particle::edit_particle;
use crate::registry_ids::v776::entity_type as older;
use crate::registry_ids::v777::data_component_type::PROFILE;
use crate::registry_ids::v777::entity_type as newer;
use crate::stack::Stacks;
use crate::stack_edit;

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
    let tail = take(&mut input, 9)?;
    if !input.is_empty() {
        return Err(MALFORMED);
    }
    out.edit(&mut session.edits, target::ENTITY_POSITION_SYNC, &[], |e| {
        let here = e.here();
        let moved = [0u8; POSITION];
        e.insert(&here, &(VarInt(entity), position, moved, RawBytes(tail)))
    })?;
    Ok(true)
}

pub(crate) fn relative_move(
    edits: &mut Edits,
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
            out.edit(edits, target::MOVE_ENTITY_ROT, &[], |e| {
                let here = e.here();
                e.insert(&here, &(VarInt(entity), angles, on_ground))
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
                    shift(out, edits, entity, sum, None, 0)?;
                    sum = delta.map(i32::from);
                } else {
                    sum = next;
                }
                pending = true;
            }
            shift(out, edits, entity, sum, angles, on_ground)?;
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
    edits: &mut Edits,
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
    let mut delta = [0i16; 3];
    for (axis, value) in delta.iter_mut().zip(sum) {
        *axis = i16::try_from(value).map_err(|_| TranslateError::Internal)?;
    }
    out.edit(edits, id, &[], |e| {
        let here = e.here();
        e.insert(&here, &(VarInt(entity), delta))?;
        if let Some(angles) = angles {
            e.insert(&here, &angles)?;
        }
        e.insert(&here, &on_ground)
    })
}

pub(crate) fn add_entity(
    down: &Remaps,
    edits: &mut Edits,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<bool, TranslateError> {
    let mut entity = 0;
    out.edit(edits, target::ADD_ENTITY, body, |e| {
        entity = e.read::<VarInt>()?.value().0;
        e.bytes(16)?;
        let source = e.read::<VarInt>()?;
        let kind = u32::try_from(source.value().0).map_err(|_| MALFORMED)?;
        let mapped = if kind == newer::CUSHION {
            i32::try_from(older::INTERACTION).map_err(|_| TranslateError::Internal)?
        } else {
            down.entity_type.wire(kind)?
        };
        if mapped != source.value().0 {
            e.replace(&source, &VarInt(mapped))?;
        }
        e.bytes(POSITION)?;
        let low = *e.read::<u8>()?.value();
        if low != 0 {
            e.bytes(5)?;
            if low & 4 != 0 {
                e.read::<VarInt>()?;
            }
        }
        e.bytes(3)?;
        if kind == newer::FALLING_BLOCK {
            e.map_var_int(&down.block_state)?;
        }
        Ok(())
    })?;
    if is_cushion(body)? {
        out.edit(edits, target::SET_ENTITY_DATA, &[], |e| {
            let here = e.here();
            let width = cushion_value(CUSHION_WIDTH_INDEX, FLOAT_SERIALIZER);
            let height = cushion_value(CUSHION_HEIGHT_INDEX, FLOAT_SERIALIZER);
            let response = cushion_value(CUSHION_RESPONSE_INDEX, BOOL_SERIALIZER);
            e.insert(&here, &(VarInt(entity), width, CUSHION_WIDTH))?;
            e.insert(&here, &(height, CUSHION_HEIGHT))?;
            e.insert(&here, &(response, 1u8, ENTITY_DATA_END))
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

fn cushion_value(index: u8, serializer: i32) -> (u8, VarInt) {
    (index, VarInt(serializer))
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
    out.edit(&mut session.edits, target::SET_ENTITY_DATA, body, |e| {
        e.read::<VarInt>()?;
        let mut kept = 0usize;
        let mut seen = 0usize;
        loop {
            let entry = e.span(|e| {
                if *e.read::<u8>()?.value() == ENTITY_DATA_END {
                    return Ok(None);
                }
                entity_data_value(&mut stacks, e).map(Some)
            })?;
            match *entry.value() {
                None => break,
                Some(Some(lost)) => {
                    stacks.count_drops(lost);
                    kept = kept.saturating_add(1);
                }
                Some(None) => e.remove(&entry)?,
            }
            seen = seen.saturating_add(1);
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
    e: &mut Editor<'_, '_>,
) -> Result<Option<u64>, TranslateError> {
    let down = stacks.remaps();
    let serializer = e.read::<VarInt>()?.value().0;
    if serializer == DYE_COLOUR_SERIALIZER {
        e.read::<VarInt>()?;
        return Ok(None);
    }
    edit_entity_value(e, serializer, |e, value| match value {
        IdValue::Stack => stack_edit::down(stacks, e),
        IdValue::Profile => {
            let mut rest = e.rest();
            SHAPES_777
                .check(ComponentType(PROFILE), &mut rest, 0)
                .map_err(|_| MALFORMED)?;
            e.read_to(rest).map(drop)
        }
        IdValue::BlockState => e.map_var_int(&down.block_state).map(drop),
        IdValue::OptionalBlockState => {
            let source = e.read::<VarInt>()?;
            let state = u32::try_from(source.value().0).map_err(|_| MALFORMED)?;
            let mapped = if state == 0 {
                0
            } else {
                down.block_state.wire(state)?
            };
            if mapped != source.value().0 {
                e.replace(&source, &VarInt(mapped))?;
            }
            Ok(())
        }
        IdValue::Particle => edit_particle(stacks, e),
    })
    .map(Some)
}

fn edit_entity_value<'a>(
    e: &mut Editor<'a, '_>,
    serializer: i32,
    mut ids: impl FnMut(&mut Editor<'a, '_>, IdValue) -> Result<(), TranslateError>,
) -> Result<u64, TranslateError> {
    match *serializer_value(serializer)? {
        Value::Fixed(len) => e.bytes(len).map(drop),
        Value::OptionalFixed(len) => {
            if *e.read::<u8>()?.value() != 0 {
                e.bytes(len)?;
            }
            Ok(())
        }
        Value::VarInt => e.read::<VarInt>().map(drop),
        Value::VarInts(count) => (0..count).try_for_each(|_| e.read::<VarInt>().map(drop)),
        Value::VarLong => e.read::<VarLong>().map(drop),
        Value::String => e.read::<&[u8]>().map(drop),
        Value::Text => {
            let text = e.read::<WireNbt>()?;
            return HOVERS.edit_text(e, &text);
        }
        Value::OptionalText => return HOVERS.edit_optional_text(e),
        Value::Particles => {
            let count = e.read::<VarInt>()?.value().0;
            (0..count).try_for_each(|_| ids(e, IdValue::Particle))
        }
        Value::OptionalGlobalPos => {
            if *e.read::<u8>()?.value() != 0 {
                e.read::<&[u8]>()?;
                e.bytes(8)?;
            }
            Ok(())
        }
        Value::Id(id) => ids(e, id),
    }
    .map(|()| 0)
}

fn serializer_value(serializer: i32) -> Result<&'static Value, TranslateError> {
    usize::try_from(serializer)
        .ok()
        .and_then(|index| ENTITY_DATA_SERIALIZERS.get(index))
        .ok_or(MALFORMED)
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
    match *serializer_value(serializer)? {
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
