use alloc::vec::Vec;
use mcrs_minecraft_protocol_clientbound::level_event;

use mcrs_minecraft_chunk::{NON_AIR_COUNT_BYTES, POSITION_BYTES, SECTION_COUNTS_BYTES};

use mcrs_minecraft_protocol_translation_core::{
    Edits, Frame, HopContext, MALFORMED, Records, TranslateError,
};
use mcrs_minecraft_protocol_translation_rules::{Ctx, Handled, block_entities_counted};
use mcrs_minecraft_protocol_translation_rules::{SectionCounts, map_chunk_sections};

use crate::body;
use crate::state::State;
use mcrs_minecraft_protocol_clientbound::packet_ids::v774 as clientbound_target;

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
        clientbound_target::play_clientbound::LEVEL_CHUNK_WITH_LIGHT,
        body,
        |e| {
            map_chunk_sections(e, scratch, &hop.down.block_state, SECTIONS)?;
            block_entities_counted(e, degraded, body::keys)
        },
    )
}

fn level_event(
    hop: &HopContext,
    edits: &mut Edits,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    out.edit(
        edits,
        clientbound_target::play_clientbound::LEVEL_EVENT,
        body,
        |e| {
            let event = *e.read::<i32>()?.value();
            e.bytes(POSITION_BYTES)?;
            let data = e.read::<i32>()?;
            if !level_event::BLOCK_STATE_777.contains(&event) {
                return Ok(());
            }
            let state = u32::try_from(*data.value()).map_err(|_| MALFORMED)?;
            let mapped = i32::try_from(hop.down.block_state.map(state)?)
                .map_err(|_| TranslateError::Internal)?;
            if mapped != *data.value() {
                e.replace(&data, &mapped)?;
            }
            Ok(())
        },
    )
}
