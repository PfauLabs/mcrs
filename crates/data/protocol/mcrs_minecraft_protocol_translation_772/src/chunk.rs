use mcrs_minecraft_chunk::NON_AIR_COUNT_BYTES;
use mcrs_minecraft_protocol_translation_core::{
    Frame, HopContext, Records, SessionState, TranslateError,
};
use mcrs_minecraft_protocol_translation_rules::{Ctx, Handled};
use mcrs_minecraft_protocol_translation_rules::{SectionCounts, map_chunk_sections};
use mcrs_minecraft_protocol_translation_rules::{
    block_entities, block_entity_data, block_entity_types,
};

use crate::body;
use crate::state::State;
use mcrs_minecraft_protocol_clientbound::packet_ids::v772 as clientbound_target;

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
        clientbound_target::play_clientbound::BLOCK_ENTITY_DATA,
        body::keys,
        frame.body,
        &mut c.out,
    )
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
    let scratch = &mut session.scratch;
    let degraded = &mut session.counters.degraded;
    out.edit(
        &mut session.edits,
        clientbound_target::play_clientbound::LEVEL_CHUNK_WITH_LIGHT,
        body,
        |e| {
            map_chunk_sections(e, scratch, &hop.down.block_state, SECTIONS)?;
            block_entities(e, &types, body::keys, |_, _| Ok(0), degraded)
        },
    )
}
