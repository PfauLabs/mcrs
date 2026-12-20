use mcrs_minecraft_protocol::RawBytes;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_clientbound::head;
use mcrs_minecraft_protocol_field::entity::METADATA_END;
use mcrs_minecraft_protocol_field::entity_data_index::{
    CUSHION_HEIGHT_INDEX, CUSHION_RESPONSE_INDEX, CUSHION_WIDTH_INDEX,
};
use mcrs_minecraft_protocol_translation_rules::Handled;

use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_shape::SHAPES_777;
use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol_clientbound::packet_ids::v776::play_clientbound as target;
use mcrs_minecraft_protocol_field::{ENTITY_DATA_776, ENTITY_DATA_777, EntityDataKind, IdValue};
use mcrs_minecraft_protocol_translation_core::{
    Editor, Edits, HopContext, MALFORMED, Records, Remaps, SessionState, TranslateError,
};
use mcrs_minecraft_protocol_translation_rules::entity_value;

use crate::body::HOVERS;
use crate::particle::particle;
use crate::stack;
use mcrs_minecraft_entity_type_key::entity_type_keys::{
    ENTITY_TYPE_776, ENTITY_TYPE_777, EntityType,
};
use mcrs_minecraft_item_component_key::data_component_type_keys::{
    DATA_COMPONENT_TYPE_777, DataComponentType,
};
use mcrs_minecraft_protocol_translation_rules::Stacks;

const CUSHION_WIDTH: f32 = 1.0;
const CUSHION_HEIGHT: f32 = 0.25;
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
) -> Result<Handled, TranslateError> {
    let mut input = body;
    let entity = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
    let position = match VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0 {
        0 => Some(<[u8; head::POSITION_BYTES]>::decode(&mut input).map_err(|_| MALFORMED)?),
        1 => {
            let steps = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
            let mut last = None;
            for _ in 0..steps {
                last =
                    Some(<[u8; head::POSITION_BYTES]>::decode(&mut input).map_err(|_| MALFORMED)?);
                VarInt::decode(&mut input).map_err(|_| MALFORMED)?;
            }
            last
        }
        _ => return Err(MALFORMED),
    };
    let Some(position) = position else {
        session.count_drop();
        return Ok(Handled::Done);
    };
    let (tail, rest) = input.split_at_checked(9).ok_or(MALFORMED)?;
    input = rest;
    if !input.is_empty() {
        return Err(MALFORMED);
    }
    out.edit(&mut session.edits, target::ENTITY_POSITION_SYNC, &[], |e| {
        let here = e.here();
        let moved = [0u8; head::POSITION_BYTES];
        e.insert(&here, &(VarInt(entity), position, moved, RawBytes(tail)))
    })?;
    Ok(Handled::Done)
}

pub(crate) fn relative_move(
    edits: &mut Edits,
    kind: Move,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<Handled, TranslateError> {
    let mut input = body;
    let entity = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
    match kind {
        Move::Rot => {
            let on_ground = u8::decode(&mut input).map_err(|_| MALFORMED)?;
            let angles = <[u8; 2]>::decode(&mut input).map_err(|_| MALFORMED)?;
            out.edit(edits, target::MOVE_ENTITY_ROT, &[], |e| {
                let here = e.here();
                e.insert(&here, &(VarInt(entity), angles, on_ground))
            })?;
        }
        Move::Pos | Move::PosRot => {
            let properties = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
            let on_ground = u8::from(properties & STEP_ON_GROUND != 0);
            let steps = u32::try_from(properties >> 1).map_err(|_| MALFORMED)?;
            let mut ahead = input;
            for _ in 0..steps.max(1) {
                step(&mut ahead, steps)?;
            }
            let angles = match kind {
                Move::PosRot => Some(<[u8; 2]>::decode(&mut ahead).map_err(|_| MALFORMED)?),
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
    Ok(Handled::Done)
}

fn step(input: &mut &[u8], steps: u32) -> Result<[i16; 3], TranslateError> {
    if steps > 0 {
        VarInt::decode(input).map_err(|_| MALFORMED)?;
    }
    let x = i16::decode(input).map_err(|_| MALFORMED)?;
    let y = i16::decode(input).map_err(|_| MALFORMED)?;
    let z = i16::decode(input).map_err(|_| MALFORMED)?;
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
) -> Result<Handled, TranslateError> {
    let mut entity = 0;
    out.edit(edits, target::ADD_ENTITY, body, |e| {
        entity = e.read::<VarInt>()?.value().0;
        e.bytes(16)?;
        let source = e.read::<VarInt>()?;
        let kind = u32::try_from(source.value().0).map_err(|_| MALFORMED)?;
        let key = ENTITY_TYPE_777.key(kind);
        let mapped = if key == Some(EntityType::Cushion) {
            ENTITY_TYPE_776
                .id(EntityType::Interaction)
                .and_then(|id| i32::try_from(id).ok())
                .ok_or(TranslateError::Internal)?
        } else {
            down.entity_type.wire(kind)?
        };
        if mapped != source.value().0 {
            e.replace(&source, &VarInt(mapped))?;
        }
        e.bytes(head::POSITION_BYTES)?;
        let low = *e.read::<u8>()?.value();
        if low != 0 {
            e.bytes(5)?;
            if low & 4 != 0 {
                e.read::<VarInt>()?;
            }
        }
        e.bytes(3)?;
        if key == Some(EntityType::FallingBlock) {
            e.map_var_int(&down.block_state)?;
        }
        Ok(())
    })?;
    if is_cushion(body)? {
        out.edit(edits, target::SET_ENTITY_DATA, &[], |e| {
            let here = e.here();
            let width = cushion_value(CUSHION_WIDTH_INDEX, EntityDataKind::Float)?;
            let height = cushion_value(CUSHION_HEIGHT_INDEX, EntityDataKind::Float)?;
            let response = cushion_value(CUSHION_RESPONSE_INDEX, EntityDataKind::Boolean)?;
            e.insert(&here, &(VarInt(entity), width, CUSHION_WIDTH))?;
            e.insert(&here, &(height, CUSHION_HEIGHT))?;
            e.insert(&here, &(response, 1u8, METADATA_END))
        })?;
    }
    Ok(Handled::Done)
}

fn is_cushion(body: &[u8]) -> Result<bool, TranslateError> {
    let mut input = body;
    VarInt::decode(&mut input).map_err(|_| MALFORMED)?;
    input = input.get(16..).ok_or(MALFORMED)?;
    let kind = u32::try_from(VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0);
    Ok(kind.ok().and_then(|kind| ENTITY_TYPE_777.key(kind)) == Some(EntityType::Cushion))
}

fn cushion_value(index: u8, kind: EntityDataKind) -> Result<(u8, VarInt), TranslateError> {
    let serializer = ENTITY_DATA_776.id(kind).ok_or(TranslateError::Internal)?;
    Ok((index, VarInt(serializer)))
}

pub(crate) fn entity_data(
    hop: &HopContext,
    session: &mut SessionState,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<Handled, TranslateError> {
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
                if *e.read::<u8>()?.value() == METADATA_END {
                    return Ok(None);
                }
                entity_data_value(&mut stacks, e).map(Some)
            })?;
            match *entry.value() {
                None => break,
                Some(Some(lost)) => {
                    stacks.count(lost);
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
    Ok(Handled::Done)
}

fn entity_data_value(
    stacks: &mut Stacks<'_>,
    e: &mut Editor<'_, '_>,
) -> Result<Option<u64>, TranslateError> {
    let down = stacks.remaps();
    let serializer = e.read::<VarInt>()?.value().0;
    if ENTITY_DATA_777.kind(serializer) == Some(EntityDataKind::DyeColor) {
        e.read::<VarInt>()?;
        return Ok(None);
    }
    entity_value(
        e,
        &ENTITY_DATA_777,
        serializer,
        &HOVERS,
        |e, value| match value {
            IdValue::Stack => stack::down(stacks, e),
            IdValue::Profile => {
                let mut rest = e.rest();
                let profile = DATA_COMPONENT_TYPE_777
                    .id_u16(DataComponentType::Profile)
                    .ok_or(MALFORMED)?;
                SHAPES_777
                    .check(ComponentType(profile), &mut rest, 0)
                    .map_err(|_| MALFORMED)?;
                e.read_to(rest).map(drop)
            }
            IdValue::BlockState => e.map_var_int(&down.block_state).map(drop),
            IdValue::OptionalBlockState => e.map_optional_block_state(&down.block_state),
            IdValue::Particle => particle(stacks, e),
        },
    )
    .map(Some)
}
