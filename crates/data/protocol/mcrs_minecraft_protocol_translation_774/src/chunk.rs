use alloc::vec::Vec;

use mcrs_minecraft_protocol::RawBytes;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_layout::{
    BLOCK_EVENT_HEAD, BLOCK_STATE_EVENTS, ENTRY_HEADER_BYTES, NON_AIR_COUNT_BYTES, POSITION_BYTES,
};

use mcrs_minecraft_protocol_translation_core::ids::v774 as target;
use mcrs_minecraft_protocol_translation_core::{
    Edits, Frame, HopContext, MALFORMED, Records, TranslateError,
};
use mcrs_minecraft_protocol_translation_rules::{Ctx, Handled, block_entity_counted};
use mcrs_minecraft_protocol_translation_rules::{SECTION_COUNTS_BYTES, map_section_updates};
use mcrs_minecraft_protocol_translation_rules::{SectionCounts, map_sections};

use crate::body;
use crate::state::State;

const SECTIONS: SectionCounts = SectionCounts {
    read: SECTION_COUNTS_BYTES,
    kept: NON_AIR_COUNT_BYTES,
};

pub(crate) fn level_chunk_packet(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let session = &mut *c.session;
    level_chunk(
        c.hop,
        &mut session.edits,
        &mut session.scratch,
        &mut session.counters.degraded,
        frame.body,
        &mut c.out,
    )
    .map(|()| Handled::Done)
}

pub(crate) fn block_entity_data(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let session = &mut *c.session;
    let degraded = &mut session.counters.degraded;
    c.out
        .edit(
            &mut session.edits,
            target::play_clientbound::BLOCK_ENTITY_DATA,
            frame.body,
            |e| {
                e.bytes(POSITION_BYTES)?;
                e.read::<VarInt>()?;
                block_entity_counted(e, degraded, body::keys)
            },
        )
        .map(|()| Handled::Done)
}

pub(crate) fn block_update(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let down = &c.hop.down;
    c.out
        .edit(
            &mut c.session.edits,
            target::play_clientbound::BLOCK_UPDATE,
            frame.body,
            |e| {
                e.bytes(POSITION_BYTES)?;
                e.map_var_int(&down.block_state).map(drop)
            },
        )
        .map(|()| Handled::Done)
}

pub(crate) fn section_blocks_update(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let down = &c.hop.down;
    c.out
        .edit(
            &mut c.session.edits,
            target::play_clientbound::SECTION_BLOCKS_UPDATE,
            frame.body,
            |e| map_section_updates(e, &down.block_state),
        )
        .map(|()| Handled::Done)
}

pub(crate) fn block_event(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let down = &c.hop.down;
    c.out
        .edit(
            &mut c.session.edits,
            target::play_clientbound::BLOCK_EVENT,
            frame.body,
            |e| {
                e.bytes(BLOCK_EVENT_HEAD)?;
                e.map_var_int(&down.block).map(drop)
            },
        )
        .map(|()| Handled::Done)
}

pub(crate) fn level_event_packet(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    level_event(c.hop, &mut c.session.edits, frame.body, &mut c.out).map(|()| Handled::Done)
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
            map_sections(data.value(), scratch, &hop.down.block_state, SECTIONS)?;
            let len = i32::try_from(scratch.len()).map_err(|_| MALFORMED)?;
            e.replace(&data, &(VarInt(len), RawBytes(scratch)))?;
            for _ in 0..*e.length()?.value() {
                e.bytes(ENTRY_HEADER_BYTES)?;
                e.read::<VarInt>()?;
                block_entity_counted(e, degraded, body::keys)?;
            }
            Ok(())
        },
    )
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
