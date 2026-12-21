use mcrs_minecraft_protocol::RawBytes;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_clientbound::head;
use mcrs_minecraft_protocol_field::entity::METADATA_END;
use mcrs_minecraft_protocol_field::entity_data_index::{
    CUSHION_HEIGHT_INDEX, CUSHION_RESPONSE_INDEX, CUSHION_WIDTH_INDEX,
};
use mcrs_minecraft_protocol_translation_rules::Handled;

use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol_clientbound::packet_ids::v776::play_clientbound as target;
use mcrs_minecraft_protocol_field::EntityDataKind;
use mcrs_minecraft_protocol_translation_core::{
    Edits, HopContext, MALFORMED, Records, Remaps, SessionState, TranslateError,
};
use mcrs_minecraft_protocol_translation_rules::{
    DataEntry, DataPacket, Walks, map_entity_data, map_entity_value,
};

use crate::body::HOVERS;
use crate::particle::particle;
use crate::stack;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;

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
    let (Some(older), Some(newer)) = (down.to.entity_types, down.from.entity_types) else {
        return Err(TranslateError::Internal);
    };
    let interaction = older
        .id(EntityType::Interaction)
        .and_then(|id| i32::try_from(id).ok());
    let added = mcrs_minecraft_protocol_translation_rules::add_entity(
        down,
        edits,
        target::ADD_ENTITY,
        |kind| interaction.filter(|_| newer.key(kind) == Some(EntityType::Cushion)),
        body,
        out,
    )?;
    if newer.key(added.kind) == Some(EntityType::Cushion) {
        out.edit(edits, target::SET_ENTITY_DATA, &[], |e| {
            let here = e.here();
            let width = cushion_value(down, CUSHION_WIDTH_INDEX, EntityDataKind::Float)?;
            let height = cushion_value(down, CUSHION_HEIGHT_INDEX, EntityDataKind::Float)?;
            let response = cushion_value(down, CUSHION_RESPONSE_INDEX, EntityDataKind::Boolean)?;
            e.insert(&here, &(VarInt(added.entity), width, CUSHION_WIDTH))?;
            e.insert(&here, &(height, CUSHION_HEIGHT))?;
            e.insert(&here, &(response, 1u8, METADATA_END))
        })?;
    }
    Ok(Handled::Done)
}

fn cushion_value(
    down: &Remaps,
    index: u8,
    kind: EntityDataKind,
) -> Result<(u8, VarInt), TranslateError> {
    let serializer = down
        .to
        .entity_data
        .id(kind)
        .ok_or(TranslateError::Internal)?;
    Ok((index, VarInt(serializer)))
}

pub(crate) fn entity_data(
    hop: &HopContext,
    session: &mut SessionState,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<Handled, TranslateError> {
    let packet = DataPacket {
        target: target::SET_ENTITY_DATA,
        body,
        untyped_from: None,
    };
    map_entity_data(hop, session, out, packet, |stacks, e, _| {
        let serializer = e.read::<VarInt>()?.value().0;
        if stacks.remaps().from.entity_data.kind(serializer) == Some(EntityDataKind::DyeColor) {
            e.read::<VarInt>()?;
            return Ok(DataEntry::Removed);
        }
        let lost = map_entity_value(
            stacks,
            e,
            serializer,
            &HOVERS,
            Walks {
                stack: stack::down,
                particle,
            },
        )?;
        stacks.count(lost);
        Ok(DataEntry::Kept)
    })?;
    Ok(Handled::Done)
}
