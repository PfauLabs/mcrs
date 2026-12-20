use alloc::vec::Vec;

use mcrs_minecraft_protocol::RawBytes;
use mcrs_minecraft_protocol::VarInt;

use mcrs_minecraft_protocol_translation_core::ids::{v774 as target, v775 as source};
use mcrs_minecraft_protocol_translation_core::{
    Editor, Edits, HopContext, MALFORMED, Records, Remap, SessionState, TranslateError,
};
use mcrs_minecraft_protocol_translation_rules::block_entity_nbt;
use mcrs_minecraft_protocol_translation_rules::{
    SECTION_COUNTS_BYTES, copy_biomes, map_block_states, map_section_updates,
};

use crate::body;

const POSITION_BYTES: usize = 8;
const ENTRY_HEADER_BYTES: usize = 3;
const BLOCK_EVENT_HEAD: usize = 10;
const NON_AIR_COUNT_BYTES: usize = 2;
const BLOCK_STATE_EVENTS: [i32; 2] = [2001, 3008];

pub(crate) fn down(
    hop: &HopContext,
    session: &mut SessionState,
    id: i32,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<bool, TranslateError> {
    let edits = &mut session.edits;
    let degraded = &mut session.counters.degraded;
    let written = match id {
        source::play_clientbound::LEVEL_CHUNK_WITH_LIGHT => {
            level_chunk(hop, edits, &mut session.scratch, degraded, body, out)
        }
        source::play_clientbound::BLOCK_ENTITY_DATA => out.edit(
            edits,
            target::play_clientbound::BLOCK_ENTITY_DATA,
            body,
            |e| {
                e.bytes(POSITION_BYTES)?;
                e.read::<VarInt>()?;
                block_entity(e, degraded)
            },
        ),
        source::play_clientbound::BLOCK_UPDATE => {
            out.edit(edits, target::play_clientbound::BLOCK_UPDATE, body, |e| {
                e.bytes(POSITION_BYTES)?;
                e.map_var_int(&hop.down.block_state).map(drop)
            })
        }
        source::play_clientbound::SECTION_BLOCKS_UPDATE => out.edit(
            edits,
            target::play_clientbound::SECTION_BLOCKS_UPDATE,
            body,
            |e| map_section_updates(e, &hop.down.block_state),
        ),
        source::play_clientbound::BLOCK_EVENT => {
            out.edit(edits, target::play_clientbound::BLOCK_EVENT, body, |e| {
                e.bytes(BLOCK_EVENT_HEAD)?;
                e.map_var_int(&hop.down.block).map(drop)
            })
        }
        source::play_clientbound::LEVEL_EVENT => level_event(hop, edits, body, out),
        _ => return Ok(false),
    };
    written.map(|()| true)
}

fn level_chunk(
    hop: &HopContext,
    edits: &mut Edits,
    scratch: &mut Vec<u8>,
    degraded: &mut u64,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    out.edit(
        edits,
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
            sections(data.value(), scratch, &hop.down.block_state)?;
            let len = i32::try_from(scratch.len()).map_err(|_| MALFORMED)?;
            e.replace(&data, &(VarInt(len), RawBytes(scratch)))?;
            for _ in 0..*e.length()?.value() {
                e.bytes(ENTRY_HEADER_BYTES)?;
                e.read::<VarInt>()?;
                block_entity(e, degraded)?;
            }
            Ok(())
        },
    )
}

fn block_entity(e: &mut Editor<'_, '_>, degraded: &mut u64) -> Result<(), TranslateError> {
    *degraded = degraded.saturating_add(block_entity_nbt(e, body::keys)?);
    Ok(())
}

fn sections(data: &[u8], out: &mut Vec<u8>, states: &Remap) -> Result<(), TranslateError> {
    let mut input = data;
    while !input.is_empty() {
        let (counts, rest) = input
            .split_at_checked(SECTION_COUNTS_BYTES)
            .ok_or(MALFORMED)?;
        input = rest;
        let non_air = counts.get(..NON_AIR_COUNT_BYTES).ok_or(MALFORMED)?;
        out.extend_from_slice(non_air);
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
    out.edit(edits, target::play_clientbound::LEVEL_EVENT, body, |e| {
        let event = *e.read::<i32>()?.value();
        e.bytes(POSITION_BYTES)?;
        let data = e.read::<i32>()?;
        if !BLOCK_STATE_EVENTS.contains(&event) {
            return Ok(());
        }
        let state = u32::try_from(*data.value()).map_err(|_| MALFORMED)?;
        let mapped = i32::try_from(hop.down.block_state.map(state)?)
            .map_err(|_| TranslateError::Internal)?;
        if mapped != *data.value() {
            e.replace(&data, &mapped)?;
        }
        Ok(())
    })
}
