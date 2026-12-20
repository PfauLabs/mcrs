use alloc::vec::Vec;

use mcrs_minecraft_protocol::{Decode, RawBytes, VarInt};
use mcrs_minecraft_protocol_translation_core::ids::{v772 as target, v773 as source};
use mcrs_minecraft_protocol_translation_core::{
    Edits, HopContext, MALFORMED, Records, Remap, SessionState, TranslateError,
};
use mcrs_minecraft_protocol_translation_rules::{
    block_entities, block_entity_data, block_entity_types, copy_biomes, map_block_states,
    map_section_updates,
};

use crate::body;

const POSITION_BYTES: usize = 8;
const BLOCK_EVENT_HEAD: usize = 10;
const BLOCK_STATE_EVENTS: [i32; 2] = [2001, 3008];
const NON_AIR_COUNT_BYTES: usize = 2;

pub(crate) fn down(
    hop: &HopContext,
    session: &mut SessionState,
    id: i32,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<bool, TranslateError> {
    match id {
        source::play_clientbound::LEVEL_CHUNK_WITH_LIGHT => {
            level_chunk(hop, session, body, out).map(|()| true)
        }
        source::play_clientbound::BLOCK_ENTITY_DATA => block_entity_data(
            hop,
            session,
            target::play_clientbound::BLOCK_ENTITY_DATA,
            body::keys,
            body,
            out,
        )
        .map(|()| true),
        source::play_clientbound::BLOCK_UPDATE => out
            .edit(
                &mut session.edits,
                target::play_clientbound::BLOCK_UPDATE,
                body,
                |e| {
                    e.bytes(POSITION_BYTES)?;
                    e.map_var_int(&hop.down.block_state).map(drop)
                },
            )
            .map(|()| true),
        source::play_clientbound::SECTION_BLOCKS_UPDATE => out
            .edit(
                &mut session.edits,
                target::play_clientbound::SECTION_BLOCKS_UPDATE,
                body,
                |e| map_section_updates(e, &hop.down.block_state),
            )
            .map(|()| true),
        source::play_clientbound::BLOCK_EVENT => out
            .edit(
                &mut session.edits,
                target::play_clientbound::BLOCK_EVENT,
                body,
                |e| {
                    e.bytes(BLOCK_EVENT_HEAD)?;
                    e.map_var_int(&hop.down.block).map(drop)
                },
            )
            .map(|()| true),
        source::play_clientbound::LEVEL_EVENT => {
            level_event(hop, &mut session.edits, body, out).map(|()| true)
        }
        _ => Ok(false),
    }
}

fn level_chunk(
    hop: &HopContext,
    session: &mut SessionState,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    let types = block_entity_types(hop)?;
    let mut scratch = core::mem::take(&mut session.scratch);
    let degraded = &mut session.counters.degraded;
    let written = out.edit(
        &mut session.edits,
        target::play_clientbound::LEVEL_CHUNK_WITH_LIGHT,
        body,
        |e| {
            e.bytes(2 * size_of::<i32>())?;
            for _ in 0..*e.length()?.value() {
                e.read::<VarInt>()?;
                let longs = *e.length()?.value();
                e.bytes(longs.checked_mul(size_of::<i64>()).ok_or(MALFORMED)?)?;
            }
            let data = e.span(|e| {
                let len = *e.length()?.value();
                e.bytes(len).map(|data| *data.value())
            })?;
            scratch.clear();
            sections(data.value(), &mut scratch, &hop.down.block_state)?;
            let len = i32::try_from(scratch.len()).map_err(|_| MALFORMED)?;
            e.replace(&data, &(VarInt(len), RawBytes(&scratch)))?;
            block_entities(e, &types, body::keys, |_, _| Ok(0), degraded)
        },
    );
    session.scratch = scratch;
    written
}

fn sections(data: &[u8], out: &mut Vec<u8>, states: &Remap) -> Result<(), TranslateError> {
    let mut input = data;
    while !input.is_empty() {
        let (counts, rest) = input
            .split_at_checked(NON_AIR_COUNT_BYTES)
            .ok_or(MALFORMED)?;
        input = rest;
        out.extend_from_slice(counts);
        map_block_states(&mut input, out, states)?;
        copy_biomes(&mut input, out)?;
    }
    Ok(())
}

fn level_event(
    hop: &HopContext,
    edits: &mut Edits,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    let mut input = body;
    let event = i32::decode(&mut input).map_err(|_| MALFORMED)?;
    if !BLOCK_STATE_EVENTS.contains(&event) {
        return out.copy(target::play_clientbound::LEVEL_EVENT, body);
    }
    let (position, mut input) = input.split_at_checked(POSITION_BYTES).ok_or(MALFORMED)?;
    let data = i32::decode(&mut input).map_err(|_| MALFORMED)?;
    let state = u32::try_from(data).map_err(|_| MALFORMED)?;
    let data =
        i32::try_from(hop.down.block_state.map(state)?).map_err(|_| TranslateError::Internal)?;
    out.edit(edits, target::play_clientbound::LEVEL_EVENT, &[], |e| {
        let here = e.here();
        e.insert(&here, &(event, RawBytes(position), data, RawBytes(input)))
    })
}
