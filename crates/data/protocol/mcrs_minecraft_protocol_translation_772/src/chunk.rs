use mcrs_minecraft_protocol::{Decode, RawBytes, VarInt};
use mcrs_minecraft_protocol_layout::{
    BLOCK_EVENT_HEAD, BLOCK_STATE_EVENTS, NON_AIR_COUNT_BYTES, POSITION_BYTES,
};
use mcrs_minecraft_protocol_translation_core::ids::v772 as target;
use mcrs_minecraft_protocol_translation_core::{
    Edits, Frame, HopContext, MALFORMED, Records, SessionState, TranslateError,
};
use mcrs_minecraft_protocol_translation_rules::{Ctx, Handled};
use mcrs_minecraft_protocol_translation_rules::{SectionCounts, map_sections};
use mcrs_minecraft_protocol_translation_rules::{
    block_entities, block_entity_data, block_entity_types, map_section_updates,
};

use crate::body;
use crate::state::State;

const SECTIONS: SectionCounts = SectionCounts {
    read: NON_AIR_COUNT_BYTES,
    kept: NON_AIR_COUNT_BYTES,
};

pub(crate) fn block_entity(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    block_entity_data(
        c.hop,
        c.session,
        target::play_clientbound::BLOCK_ENTITY_DATA,
        body::keys,
        frame.body,
        &mut c.out,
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

pub(crate) fn level_chunk_packet(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    level_chunk(c.hop, c.session, frame.body, &mut c.out).map(|()| Handled::Done)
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
            map_sections(data.value(), &mut scratch, &hop.down.block_state, SECTIONS)?;
            let len = i32::try_from(scratch.len()).map_err(|_| MALFORMED)?;
            e.replace(&data, &(VarInt(len), RawBytes(&scratch)))?;
            block_entities(e, &types, body::keys, |_, _| Ok(0), degraded)
        },
    );
    session.scratch = scratch;
    written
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
